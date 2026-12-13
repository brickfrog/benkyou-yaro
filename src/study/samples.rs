use super::Course;
use serde_json::{json, Value};

pub fn samples() -> Result<Value, String> {
    let mut list = Vec::new();
    for (id, category, description) in [
        (
            "mandarin",
            "Language",
            "Build sentences, recall words and rehearse a conversation.",
        ),
        (
            "chemistry",
            "Science",
            "Work through one conversion, then solve a new one.",
        ),
        (
            "algorithms",
            "Programming",
            "Trace a dictionary, solve two problems and explain your approach.",
        ),
    ] {
        let course = sample(id)?;
        let seconds: u32 = course.items.iter().map(super::Item::cost).sum();
        list.push(json!({
            "id":id, "title":course.graph.goal.target, "category":category,
            "description":description,"placement": super::placement::useful(&course.graph), "activities":course.items.len(), "seconds":seconds,
        }));
    }
    Ok(Value::Array(list))
}

pub fn sample(name: &str) -> Result<Course, String> {
    let text = match name {
        "mandarin" => include_str!("../../assets/study/mandarin.json"),
        "chemistry" => include_str!("../../assets/study/chemistry.json"),
        "algorithms" => include_str!("../../assets/study/algorithms.json"),
        _ => return Err("choose mandarin, chemistry or algorithms".into()),
    };
    let course: Course = serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))?;
    course.validate()?;
    Ok(course)
}
