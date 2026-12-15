use serde_json::{Map, Value, json};

/// A todo to create. Omnispindle asks for lowercase project names and at
/// least three tags in `metadata.tags`, by convention.
#[derive(Debug, Clone, PartialEq)]
pub struct NewTodo {
    pub description: String,
    pub project: String,
    /// Critical, High, Medium (the server's default) or Low.
    pub priority: Option<String>,
    pub notes: Option<String>,
    /// "user" (the default) or an agent's name.
    pub target_agent: Option<String>,
    pub tags: Vec<String>,
    /// Anything else for `metadata` (files, quest_id, ...).
    pub metadata: Map<String, Value>,
}

impl NewTodo {
    pub fn new(description: impl Into<String>, project: impl Into<String>) -> NewTodo {
        NewTodo {
            description: description.into(),
            project: project.into().to_lowercase(),
            priority: None,
            notes: None,
            target_agent: None,
            tags: Vec::new(),
            metadata: Map::new(),
        }
    }

    pub fn priority(mut self, priority: impl Into<String>) -> NewTodo {
        self.priority = Some(priority.into());
        self
    }

    pub fn notes(mut self, notes: impl Into<String>) -> NewTodo {
        self.notes = Some(notes.into());
        self
    }

    pub fn for_agent(mut self, agent: impl Into<String>) -> NewTodo {
        self.target_agent = Some(agent.into());
        self
    }

    pub fn tag(mut self, tag: impl Into<String>) -> NewTodo {
        self.tags.push(tag.into());
        self
    }

    pub fn meta(mut self, key: impl Into<String>, value: Value) -> NewTodo {
        self.metadata.insert(key.into(), value);
        self
    }

    /// The `add_todo` tool arguments.
    pub fn arguments(&self) -> Value {
        let mut args = json!({ "description": self.description, "project": self.project });
        let mut metadata = self.metadata.clone();
        if !self.tags.is_empty() {
            metadata.insert("tags".into(), json!(self.tags));
        }
        if let Some(priority) = &self.priority {
            args["priority"] = json!(priority);
        }
        if let Some(notes) = &self.notes {
            args["notes"] = json!(notes);
        }
        if let Some(agent) = &self.target_agent {
            args["target_agent"] = json!(agent);
        }
        if !metadata.is_empty() {
            args["metadata"] = Value::Object(metadata);
        }
        args
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_carry_only_what_was_set() {
        let todo = NewTodo::new("Gear opens nothing", "Tinker");
        assert_eq!(
            todo.arguments(),
            json!({ "description": "Gear opens nothing", "project": "tinker" })
        );

        let todo = NewTodo::new("x", "tinker")
            .priority("Low")
            .notes("seen on 0.2.0")
            .for_agent("claude")
            .tag("ui")
            .tag("chrome")
            .meta("files", json!(["src/templates/tab_bar.html"]));
        let args = todo.arguments();
        assert_eq!(args["priority"], "Low");
        assert_eq!(args["target_agent"], "claude");
        assert_eq!(args["metadata"]["tags"], json!(["ui", "chrome"]));
        assert_eq!(args["metadata"]["files"][0], "src/templates/tab_bar.html");
    }
}
