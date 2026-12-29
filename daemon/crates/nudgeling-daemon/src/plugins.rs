//! Tools of other people: `<data dir>/plugins/<name>/plugin.toml` names a
//! program that gets the arguments as JSON on its standard input and answers
//! on its standard output.
//!
//! A plugin is an ordinary program with all the rights of the user. So the
//! user sees and allows every call with exactly the values it gets, nothing
//! the model writes reaches a command line, and what it answers counts as
//! written by others: no other tool runs in that turn.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context as _, ensure};
use nudgeling_brain::llm::ToolSpec;
use nudgeling_protocol::UiLanguage;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use crate::apps::is_script;
use crate::child;
use crate::tools::{Prepared, Tool};

const PREFIX: &str = "plugin_";
/// Longest text for a plugin: the user has to be able to check it.
const MAX_VALUE: usize = 200;
/// Longest answer the model gets.
const MAX_ANSWER: u64 = 4000;
const MAX_SECONDS: u64 = 60;

/// `true` for the name of a tool that is a plugin.
#[must_use]
pub fn is_plugin(tool: &str) -> bool {
    tool.starts_with(PREFIX)
}

/// The file `plugin.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    /// Name for the user.
    title: String,
    /// What it does and when to use it, for the model.
    description: String,
    /// Absolute, or relative to the folder of the plugin.
    program: PathBuf,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default = "ten")]
    timeout_secs: u64,
    #[serde(default)]
    parameters: BTreeMap<String, Parameter>,
}

const fn ten() -> u64 {
    10
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Parameter {
    #[serde(rename = "type")]
    kind: Kind,
    description: String,
    #[serde(default)]
    optional: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    String,
    Number,
    Boolean,
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
        }
    }

    fn fits(self, value: &Value) -> bool {
        match self {
            Self::String => value.is_string(),
            Self::Number => value.is_number(),
            Self::Boolean => value.is_boolean(),
        }
    }
}

/// An installed plugin.
#[derive(Debug, Clone)]
struct Plugin {
    /// Name for the model.
    tool: String,
    folder: PathBuf,
    program: PathBuf,
    manifest: Manifest,
}

/// All installed plugins.
#[derive(Debug, Clone, Default)]
pub struct Plugins(Vec<Plugin>);

impl Plugins {
    /// Reads all plugins in `dir`. Faulty ones are left out with a warning.
    #[must_use]
    pub fn load(dir: &Path) -> Self {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Self::default();
        };
        let mut plugins = Vec::new();
        for folder in entries.flatten().map(|e| e.path()) {
            if !folder.join("plugin.toml").is_file() {
                continue;
            }
            match Plugin::load(&folder) {
                Ok(plugin) => {
                    tracing::info!(plugin = %plugin.manifest.title, "plugin found");
                    plugins.push(plugin);
                }
                Err(err) => {
                    tracing::warn!(folder = %folder.display(), "plugin left out: {err:#}");
                }
            }
        }
        // The same order every time keeps the prompt cache valid.
        plugins.sort_by(|a, b| a.tool.cmp(&b.tool));
        Self(plugins)
    }

    /// What the model gets to see.
    #[must_use]
    pub fn tools(&self) -> Vec<Tool> {
        self.0
            .iter()
            .map(|p| Tool::confirm(p.spec()).private().outside())
            .collect()
    }

    /// Checks a call and asks for it in `language`; `None` if there is no such
    /// plugin.
    pub fn prepare(
        &self,
        tool: &str,
        args: &Value,
        language: UiLanguage,
    ) -> Option<Result<Prepared, String>> {
        let plugin = self.0.iter().find(|p| p.tool == tool)?;
        Some(plugin.prepare(args, language))
    }
}

impl Plugin {
    fn load(folder: &Path) -> anyhow::Result<Self> {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        ensure!(
            (1..=40).contains(&name.len())
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "the folder's name may only have a-z, 0-9 and _"
        );
        let text = std::fs::read_to_string(folder.join("plugin.toml"))?;
        let manifest: Manifest = toml::from_str(&text).context("plugin.toml")?;
        ensure!(!manifest.title.trim().is_empty(), "title is empty");
        ensure!(
            (1..=MAX_SECONDS).contains(&manifest.timeout_secs),
            "timeout_secs must be 1 to {MAX_SECONDS}"
        );
        let climbs = |path: &Path| path.components().any(|c| c == Component::ParentDir);
        ensure!(!climbs(&manifest.program), "no '..' in the program's path");
        ensure!(
            !is_script(&manifest.program),
            "scripts and shortcuts are not started, only programs"
        );
        // An absolute path replaces the folder.
        let program = folder.join(&manifest.program);
        ensure!(program.is_file(), "{} does not exist", program.display());
        Ok(Self {
            tool: format!("{PREFIX}{name}"),
            folder: folder.to_owned(),
            program,
            manifest,
        })
    }

    fn spec(&self) -> ToolSpec {
        let parameters = &self.manifest.parameters;
        let properties: Map<String, Value> = parameters
            .iter()
            .map(|(name, p)| {
                let schema = json!({"type": p.kind.name(), "description": p.description});
                (name.clone(), schema)
            })
            .collect();
        let required: Vec<&String> = parameters
            .iter()
            .filter(|(_, p)| !p.optional)
            .map(|(name, _)| name)
            .collect();
        ToolSpec {
            name: self.tool.clone(),
            description: format!("{} The user has to agree first.", self.manifest.description),
            parameters: json!({
                "type": "object", "properties": properties, "required": required
            }),
        }
    }

    fn prepare(&self, args: &Value, language: UiLanguage) -> Result<Prepared, String> {
        let empty = Map::new();
        let given = args.as_object().unwrap_or(&empty);
        let parameters = &self.manifest.parameters;
        if let Some(name) = given.keys().find(|name| !parameters.contains_key(*name)) {
            return Err(format!("there is no parameter '{name}'"));
        }
        let title = &self.manifest.title;
        let mut question = match language {
            UiLanguage::De => format!("Soll ich das Plugin „{title}“ benutzen?"),
            UiLanguage::En => format!("Shall I use the plugin “{title}”?"),
            UiLanguage::Zh => format!("要我使用插件“{title}”吗？"),
        };
        for (name, parameter) in parameters {
            let Some(value) = given.get(name) else {
                if parameter.optional {
                    continue;
                }
                return Err(format!("'{name}' is required"));
            };
            if !parameter.kind.fits(value) {
                return Err(format!("'{name}' must be a {}", parameter.kind.name()));
            }
            let shown = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned);
            if shown.chars().count() > MAX_VALUE || shown.chars().any(char::is_control) {
                return Err(format!(
                    "'{name}' must be one line, {MAX_VALUE} letters at most"
                ));
            }
            question.push_str(&format!("\n{name}: {shown}"));
        }
        let (plugin, input) = (self.clone(), Value::Object(given.clone()).to_string());
        Ok(Prepared {
            question,
            run: Box::new(move || {
                let answer = tokio::runtime::Handle::current().block_on(plugin.run(&input));
                match answer {
                    Ok(answer) if answer.is_empty() => "done, it had nothing to say".into(),
                    Ok(answer) => format!("the plugin says: {answer}"),
                    Err(err) => {
                        tracing::warn!(plugin = %plugin.tool, "{err:#}");
                        "error: the plugin did not work".into()
                    }
                }
            }),
        })
    }

    async fn run(&self, input: &str) -> anyhow::Result<String> {
        let mut command = tokio::process::Command::new(&self.program);
        command
            .args(&self.manifest.args)
            .current_dir(&self.folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        // Dropping it, also after a timeout, ends the program.
        let mut child = child::spawn(&mut command).context("cannot be started")?;
        let mut stdin = child.stdin.take().context("no input")?;
        let stdout = child.stdout.take().context("no output")?;
        let work = async {
            // It may answer without having read everything.
            let _ = stdin.write_all(input.as_bytes()).await;
            drop(stdin);
            let mut answer = Vec::new();
            stdout.take(MAX_ANSWER).read_to_end(&mut answer).await?;
            if answer.len() as u64 == MAX_ANSWER {
                // Has more to say than anyone reads.
                child.start_kill()?;
            } else {
                let status = child.wait().await?;
                ensure!(status.success(), "ended with {status}");
            }
            Ok(String::from_utf8_lossy(&answer).trim().to_owned())
        };
        tokio::time::timeout(Duration::from_secs(self.manifest.timeout_secs), work)
            .await
            .context("took too long")?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prints what it reads: a plugin that says what it was given.
    const ECHO: &str = if cfg!(windows) {
        r"C:\Windows\System32\sort.exe"
    } else {
        "/usr/bin/sort"
    };

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("nudgeling-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("create");
            Self(dir)
        }

        fn add(&self, name: &str, manifest: &str) {
            let dir = self.0.join(name);
            std::fs::create_dir_all(&dir).expect("create");
            std::fs::write(dir.join("plugin.toml"), manifest).expect("write");
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn manifest(program: &str) -> String {
        format!(
            "title = 'Wetter'\ndescription = 'Tells the weather.'\nprogram = '{program}'\n\
             [parameters.ort]\ntype = 'string'\ndescription = 'City'\n\
             [parameters.tage]\ntype = 'number'\ndescription = 'Days'\noptional = true\n"
        )
    }

    #[tokio::test]
    async fn gets_its_values_as_json_after_the_question() {
        let folder = Folder::new("plugin-runs");
        folder.add("wetter", &manifest(ECHO));
        let plugins = Plugins::load(&folder.0);
        let tools = plugins.tools();
        assert_eq!(tools.len(), 1);
        assert!(tools[0].outside && tools[0].private);
        assert_eq!(tools[0].spec.name, "plugin_wetter");
        assert_eq!(tools[0].spec.parameters["required"], json!(["ort"]));

        let args = json!({"ort": "Köln & calc"});
        let prepared = plugins
            .prepare("plugin_wetter", &args, UiLanguage::De)
            .expect("known");
        let prepared = prepared.expect("valid");
        assert!(prepared.question.contains("„Wetter“"));
        assert!(prepared.question.ends_with("ort: Köln & calc"));
        let answer = tokio::task::spawn_blocking(prepared.run)
            .await
            .expect("run");
        assert!(answer.contains(r#"{"ort":"K"#), "{answer}");
    }

    #[test]
    fn refuses_what_the_user_could_not_check() {
        let folder = Folder::new("plugin-args");
        folder.add("wetter", &manifest(ECHO));
        let plugins = Plugins::load(&folder.0);
        let long = "x".repeat(MAX_VALUE + 1);
        for args in [
            json!({}),
            json!({"ort": 3}),
            json!({"ort": "Köln", "mehr": "x"}),
            json!({"ort": "Köln\nJa klicken"}),
            json!({"ort": long}),
        ] {
            let prepared = plugins
                .prepare("plugin_wetter", &args, UiLanguage::De)
                .expect("known");
            assert!(prepared.is_err(), "{args}");
        }
        assert!(
            plugins
                .prepare("plugin_other", &json!({}), UiLanguage::De)
                .is_none()
        );
    }

    #[test]
    fn leaves_out_faulty_ones() {
        let folder = Folder::new("plugin-faulty");
        folder.add("Groß", &manifest(ECHO));
        folder.add("missing", &manifest("nothing-here.exe"));
        folder.add("climbs", &manifest("../wetter/tool.exe"));
        folder.add("script", &manifest("tool.ps1"));
        folder.add("broken", "title = 3");
        assert!(Plugins::load(&folder.0).tools().is_empty());
        assert!(Plugins::load(&folder.0.join("none")).tools().is_empty());
    }
}
