use crate::sayi::bicim;

pub const EXTENSION: &str = ".cube";
pub const MAX_SIZE: usize = 256;

#[derive(Debug, Clone, PartialEq)]
pub struct LutCube {
    pub size: usize,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    pub data: Vec<[f32; 3]>,
}

impl LutCube {
    pub fn parse(text: &str) -> Option<Self> {
        let mut size = None;
        let mut domain_min = [0.0; 3];
        let mut domain_max = [1.0; 3];
        let mut data = Vec::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            match parts[0].to_uppercase().as_str() {
                "TITLE" => {}
                "LUT_1D_SIZE" => return None,
                "LUT_3D_SIZE" => {
                    let n: usize = parts.get(1)?.parse().ok()?;
                    if size.is_some() || !(2..=MAX_SIZE).contains(&n) {
                        return None;
                    }
                    size = Some(n);
                }
                "DOMAIN_MIN" => domain_min = triple(parts.get(1..)?)?,
                "DOMAIN_MAX" => domain_max = triple(parts.get(1..)?)?,
                key if key.starts_with(char::is_alphabetic) => {}
                _ => {
                    if data.len() >= size?.pow(3) {
                        return None;
                    }
                    data.push(triple(&parts)?);
                }
            }
        }
        let size = size?;
        let ordered = (0..3).all(|i| domain_max[i] > domain_min[i]);
        (data.len() == size.pow(3) && ordered).then_some(Self {
            size,
            domain_min,
            domain_max,
            data,
        })
    }

    pub fn blended(&self, mix: i32) -> Self {
        let t = mix.clamp(0, 100) as f32 / 100.0;
        let n = self.size;
        let data = self
            .data
            .iter()
            .enumerate()
            .map(|(i, node)| {
                let index = [i % n, i / n % n, i / (n * n)];
                std::array::from_fn(|c| {
                    let span = self.domain_max[c] - self.domain_min[c];
                    let identity = self.domain_min[c] + span * index[c] as f32 / (n - 1) as f32;
                    identity + (node[c] - identity) * t
                })
            })
            .collect();
        Self {
            data,
            ..self.clone()
        }
    }

    pub fn to_text(&self) -> String {
        let mut text = format!(
            "LUT_3D_SIZE {}\nDOMAIN_MIN {}\nDOMAIN_MAX {}\n",
            self.size,
            row(&self.domain_min),
            row(&self.domain_max)
        );
        for node in &self.data {
            text += &row(node);
            text.push('\n');
        }
        text
    }
}

pub fn filter_path(path: &str) -> String {
    escape(&escape(path, "\\':"), "\\'[],;")
}

fn escape(text: &str, special: &str) -> String {
    let mut result = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        if special.contains(c) {
            result.push('\\');
        }
        result.push(c);
    }
    result
}

fn triple(parts: &[&str]) -> Option<[f32; 3]> {
    let mut values = [0.0; 3];
    for (value, part) in values.iter_mut().zip(parts.get(..3)?) {
        *value = part.parse().ok().filter(|v: &f32| v.is_finite())?;
    }
    Some(values)
}

fn row(values: &[f32; 3]) -> String {
    values
        .map(|v| {
            let shortest: f64 = format!("{v:.6e}").parse().unwrap_or(0.0);
            bicim(shortest, "0.######")
        })
        .join(" ")
}
