use std::io::{self, Read, Seek, SeekFrom};

use ureq::Agent;

use crate::{Result, SetupError};

const TAIL: u64 = 1 << 20;
const SKIP: u64 = 1 << 16;
const TRIES: u32 = 3;

pub struct RemoteFile {
    agent: Agent,
    url: String,
    length: u64,
    position: u64,
    tail_start: u64,
    tail: Vec<u8>,
    stream: Option<(Box<dyn Read>, u64)>,
}

impl RemoteFile {
    pub fn open(agent: &Agent, url: &str, failed: impl Fn(u16) -> SetupError) -> Result<Self> {
        let ask = |range: String| -> Result<(ureq::Body, u64, u64)> {
            let response = agent.get(url).header("Range", range).call()?;
            let status = response.status().as_u16();
            let range = response
                .headers()
                .get("Content-Range")
                .and_then(|value| value.to_str().ok())
                .and_then(parse_range);
            match (status, range) {
                (206, Some((start, length))) => Ok((response.into_body(), start, length)),
                _ => Err(failed(status)),
            }
        };
        let (_, _, length) = ask("bytes=0-0".to_owned())?;
        let wanted = length.saturating_sub(TAIL);
        let (body, tail_start, length) = ask(format!("bytes={wanted}-{}", length.max(1) - 1))?;
        let mut tail = Vec::new();
        body.into_reader().take(TAIL).read_to_end(&mut tail)?;
        if tail_start + tail.len() as u64 != length {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
        }
        Ok(Self {
            agent: agent.clone(),
            url: url.to_owned(),
            length,
            position: 0,
            tail_start,
            tail,
            stream: None,
        })
    }

    fn connect(&mut self) -> io::Result<&mut Box<dyn Read>> {
        let ready = match &mut self.stream {
            Some((stream, at)) if *at <= self.position && self.position - *at <= SKIP => {
                let gap = self.position - *at;
                let skipped = io::copy(&mut stream.take(gap), &mut io::sink());
                matches!(skipped, Ok(n) if n == gap)
            }
            _ => false,
        };
        if !ready {
            self.stream = None;
            let range = format!("bytes={}-{}", self.position, self.tail_start - 1);
            let response = self
                .agent
                .get(&self.url)
                .header("Range", range)
                .call()
                .map_err(io::Error::other)?;
            if response.status().as_u16() != 206 {
                return Err(io::Error::other(format!("HTTP {}", response.status())));
            }
            self.stream = Some((Box::new(response.into_body().into_reader()), self.position));
        }
        match &mut self.stream {
            Some((stream, at)) => {
                *at = self.position;
                Ok(stream)
            }
            None => Err(io::ErrorKind::NotConnected.into()),
        }
    }
}

fn parse_range(value: &str) -> Option<(u64, u64)> {
    let (range, length) = value.trim().strip_prefix("bytes ")?.split_once('/')?;
    let (start, _) = range.split_once('-')?;
    Some((start.parse().ok()?, length.parse().ok()?))
}

impl Read for RemoteFile {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() || self.position >= self.length {
            return Ok(0);
        }
        if self.position >= self.tail_start {
            let from = (self.position - self.tail_start) as usize;
            let count = (&self.tail[from..]).read(buffer)?;
            self.position += count as u64;
            return Ok(count);
        }
        let room = (self.tail_start - self.position).min(buffer.len() as u64) as usize;
        let mut last = io::Error::from(io::ErrorKind::UnexpectedEof);
        for _ in 0..TRIES {
            match self
                .connect()
                .and_then(|stream| stream.read(&mut buffer[..room]))
            {
                Ok(0) => {}
                Ok(count) => {
                    self.position += count as u64;
                    if let Some((_, at)) = &mut self.stream {
                        *at = self.position;
                    }
                    return Ok(count);
                }
                Err(e) => last = e,
            }
            self.stream = None;
        }
        Err(last)
    }
}

impl Seek for RemoteFile {
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        let position = match target {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::End(offset) => self.length.checked_add_signed(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
        };
        self.position = position.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}
