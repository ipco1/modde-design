//! The README's suggested prompts (DR17) name tools the server has, one row for each thing the spec lists agents doing.
//! A tool that is renamed breaks this test, not an agent that was told to call it.

use fc_mcp::Server;
use std::collections::HashSet;

const README: &str = include_str!("../README.md");

/// The README's "Suggested prompts" section, from its heading to the next heading.
fn prompts_section() -> &'static str {
    let start = README
        .find("### Suggested prompts (DR17)")
        .expect("the README has a suggested prompts section");
    // `start` is the position of an ASCII `#`, so one byte further is a character boundary.
    let rest = &README[start + 1..];
    let end = [rest.find("\n## "), rest.find("\n### ")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(rest.len());
    &rest[..end]
}

/// The table rows of the section, each as its cells (the capability, the prompt, the tools, the calls).
fn rows() -> Vec<Vec<&'static str>> {
    prompts_section()
        .lines()
        .filter(|line| line.starts_with("| ") && !line.starts_with("| Capability") && !line.starts_with("|:--"))
        .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
        .collect()
}

#[test]
fn every_tool_in_the_suggested_prompts_table_is_a_tool_the_server_has() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::new(dir.path().join("proj"), true);
    let tools: HashSet<&str> = server.tool_names().into_iter().collect();
    let rows = rows();
    assert!(rows.len() >= 12, "{} rows", rows.len());
    for row in rows {
        assert_eq!(row.len(), 4, "a row is capability, prompt, tools and calls: {row:?}");
        let named: Vec<&str> = row[2].split('`').skip(1).step_by(2).collect();
        assert!(!named.is_empty(), "{} names no tool", row[0]);
        for name in named {
            assert!(
                tools.contains(name),
                "the row `{}` names `{name}`, which is not a tool",
                row[0]
            );
        }
    }
}

#[test]
fn there_is_a_prompt_for_each_thing_the_spec_lists_agents_doing() {
    let capabilities: Vec<&str> = rows().iter().map(|row| row[0]).collect();
    for wanted in [
        "Board from an idea",
        "Mood board",
        "Colour palette",
        "Mind map",
        "Work plan",
        "Tidy a messy board",
        "Summarise or draft",
        "Review",
        "Guide with a framework",
        "Rebuild from a screenshot",
        "Read sources",
    ] {
        assert!(
            capabilities.contains(&wanted),
            "no suggested prompt for {wanted}: {capabilities:?}"
        );
    }
    for row in rows() {
        assert!(
            row[1].starts_with('"') && row[1].ends_with('"'),
            "a prompt is a quoted message: {}",
            row[1]
        );
    }
}
