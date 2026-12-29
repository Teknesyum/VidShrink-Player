pub fn upper(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut all = c.to_uppercase();
            match (c, all.next(), all.next()) {
                ('ı', ..) => c,
                (_, Some(one), None) => one,
                _ => c,
            }
        })
        .collect()
}
