use std::{
    path::PathBuf,
    time::{Duration, SystemTime},
};
use vidshrink_recorder::{TICKS_PER_SECOND, chapters, replay};

#[test]
fn chapter_marks_use_part_position_and_one_second_minimum() {
    let second = TICKS_PER_SECOND;
    let first = chapters::position(false, 2, second, 5_000);
    let near = chapters::position(false, 2, second, 5_001);
    let next = chapters::position(false, 2, second * 2, 5_000);
    let other = chapters::position(true, 2, 3 * second, second);
    assert!(chapters::accepts(&[], first));
    assert!(!chapters::accepts(&[first], near));
    assert!(chapters::accepts(&[first], next));
    assert!(chapters::accepts(&[first, next], other));
    let chapters = chapters::for_part(&[next, first, near, other], 0, 3 * second, "Chapter {0};#");
    assert_eq!(chapters.len(), 3);
    assert_eq!(chapters[0].end.0, second + 5_000);
    let metadata = chapters::metadata(&chapters);
    assert!(metadata.contains("END=1001\n"));
    assert!(metadata.contains("title=Chapter 2\\;\\#\n"));
}

#[test]
fn replay_picks_only_nonempty_parts_in_chronological_order() -> std::io::Result<()> {
    assert_eq!(replay::parts_for(15)?, 9);
    assert_eq!(replay::parts_for(30)?, 16);
    assert!(replay::parts_for(0).is_err());
    let part = |path: &str, age: u64, bytes| replay::ReplayPart {
        path: PathBuf::from(path),
        written: SystemTime::UNIX_EPOCH + Duration::from_secs(age),
        bytes,
    };
    let parts = [
        part("replay_001.mkv", 10, 1),
        part("replay_002.mkv", 12, 0),
        part("replay_000.mkv", 14, 3),
        part("other.mkv", 15, 1),
        part("replay_003.mkv", 2, 1),
    ];
    assert_eq!(
        replay::pick(&parts, 2)?,
        [
            PathBuf::from("replay_001.mkv"),
            PathBuf::from("replay_000.mkv")
        ]
    );
    Ok(())
}
