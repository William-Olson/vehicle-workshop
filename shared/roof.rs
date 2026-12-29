//! Match the vehicle's own clip dictionary in a flattened import.
pub fn dictionaries(model: &str, declared: &str) -> Vec<String> {
    let key = declared.trim().to_ascii_lowercase();
    if !key.is_empty() && key != "null" {
        let stem = key.strip_suffix(".ycd").unwrap_or(&key);
        if !stem.is_empty()
            && !stem.starts_with('.')
            && stem
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-+.".contains(&b))
        {
            return vec![format!("{stem}.ycd")];
        }
        return vec![];
    }
    // Some loose replacements have no vehicles.meta. Require a roof clip
    // inside the dictionary before opting in to convertible registration.
    vec![format!("va_{model}.ycd"), format!("{model}.ycd")]
}
