//! What a host reads from `tools/list`: every tool's arguments are one object, and the list stays within what a
//! model's context can hold.

use serde_json::Value;

fn listed_tools() -> Vec<Value> {
    let (mut server, _dir) = server_started_with(&[]);
    listed(&mut server)
}

#[test]
fn every_tools_arguments_are_one_object_with_no_combinator_at_the_top() {
    for tool in listed_tools() {
        let schema = tool["inputSchema"].as_object().unwrap();
        let name = &tool["name"];
        assert_eq!(schema["type"], "object", "{name}");
        assert!(schema["properties"].is_object(), "{name} lists its properties");
        for combinator in ["oneOf", "anyOf", "allOf", "not", "enum", "$ref"] {
            assert!(!schema.contains_key(combinator), "{name} has `{combinator}` at the top of its schema");
        }
    }
}

#[test]
fn every_reference_in_a_schema_points_at_a_definition_the_schema_has() {
    for tool in listed_tools() {
        let schema = &tool["inputSchema"];
        let definitions = schema.get("$defs").and_then(Value::as_object);
        let text = schema.to_string();
        for part in text.split("\"$ref\":\"#/$defs/").skip(1) {
            let target = part.split('"').next().unwrap();
            let is_defined = definitions.is_some_and(|definitions| definitions.contains_key(target));
            assert!(is_defined, "{} refers to {target}, which its $defs lack", tool["name"]);
        }
    }
}

#[test]
fn a_tool_whose_arguments_are_a_tagged_enum_lists_the_tag_as_one_string_with_its_values() {
    let tools = listed_tools();
    let tabs = tools.iter().find(|tool| tool["name"] == "document_tabs").unwrap();
    let schema = &tabs["inputSchema"];
    assert_eq!(schema["properties"]["op"]["enum"], serde_json::json!(["list", "open", "close"]));
    assert_eq!(schema["properties"]["op"]["type"], "string");
    assert!(schema["properties"]["op"]["description"].as_str().unwrap().contains("`open`: Activate a board"));
    assert_eq!(schema["properties"]["board"]["type"], "integer");
    assert_eq!(schema["required"], serde_json::json!(["op"]), "only the tag is required in every branch");
    assert!(schema["properties"].get("idempotency_key").is_some(), "the key every tool takes is still there");
}

#[test]
fn the_paste_tools_describe_a_clip_in_a_few_lines_and_the_whole_list_stays_under_its_budget() {
    let tools = listed_tools();
    let size = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap().to_string().len();
    for name in ["items_paste", "items_design_paste"] {
        assert!(size(name) < 8_000, "{name} is {} bytes: a clip is whatever items_copy answered", size(name));
    }
    let total = Value::Array(tools.clone()).to_string().len();
    // ponytail: this is a ratchet, not a target: the list was 976 KB (about 240 000 tokens) before the clip schemas
    // were shortened. Lower it when the list shrinks; raise it only with a reason.
    // ponytail: raised from 800 000 on 2026-12-03 when the Draft tracks A–L and the Design/Motion tracks were merged
    // (836 KB together, each under 800 KB alone), then to 880 000 when `design/web-8` added its tools (864 KB).
    // ponytail: raised from 880 000 on 2026-12-04 when Motion P1 landed: output (`mov`/`apng`/`webp` in every schema
    // that names a format, codec settings, templates, the render log tool) and morph, gradient stops, links and saved
    // styles (10 tools; the `motion_apply` schema carries every operation), then curves, viewer, timeline and comments
    // (972 KB together). Shrink the largest schemas and bring it
    // back down.
    // ponytail: raised from 980 000 on 2026-12-04 for the stroke stack: `Paint` carries `strokes` and the two hidden
    // colours, and `paint_update` the eyes, in every schema that embeds a paint (984 KB).
    // ponytail: raised from 990 000 on 2026-12-04 for Selection colors (`paint_replace_color`,
    // `selection_colors_read`) and the components rebuild (`instance_reset` with its groups, `instance_push`,
    // `main_restore`, `property_bind`, `component_create_multiple`, `component_instances`).
    // ponytail: raised from 1 005 000 on 2026-12-04 for comment pins (`comment_move`, `comment_delete_thread`, and
    // `presentation`, `at`, `area`, `query`, `sort`, `unread` on the comment tools; 1 008 KB). The list is past 1 MB:
    // shrinking the largest schemas is due.
    // ponytail: raised from 1 012 000 on 2026-12-04 when collaboration (the 12 `collab_*` tools) joined main
    // (1 021 KB).
    const BUDGET_BYTES: usize = 1_025_000;
    assert!(total < BUDGET_BYTES, "tools/list is {total} bytes; its budget is {BUDGET_BYTES}");
}

// ------------------------------------------------------------------------------------------------ toolsets

fn rpc(server: &mut fc_mcp::Server, method: &str, params: Value) -> Value {
    let message = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    server.handle(message).expect("a reply")
}

/// An offline server started with these command-line arguments, as a host starts it.
fn server_started_with(arguments: &[&str]) -> (fc_mcp::Server, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut args = vec!["--project".to_owned(), dir.path().join("proj").display().to_string(), "--offline".to_owned()];
    args.extend(arguments.iter().map(|argument| (*argument).to_owned()));
    let config = fc_mcp::parse_args(args).unwrap().unwrap();
    let mut server = fc_mcp::Server::new(config.root, config.force_offline);
    server.filter_tools(&config.tools);
    (server, dir)
}

fn listed(server: &mut fc_mcp::Server) -> Vec<Value> {
    rpc(server, "tools/list", serde_json::json!({}))["result"]["tools"].as_array().unwrap().clone()
}

fn names(tools: &[Value]) -> Vec<&str> {
    tools.iter().map(|tool| tool["name"].as_str().unwrap()).collect()
}

#[test]
fn a_draft_server_lists_the_mood_board_tools_only_and_its_instructions_leave_out_design_and_motion() {
    let (mut all, _all_dir) = server_started_with(&[]);
    let (mut draft, _draft_dir) = server_started_with(&["--toolset", "draft"]);
    let all_tools = listed(&mut all);
    let draft_tools = listed(&mut draft);
    let draft_names = names(&draft_tools);
    let kept = ["board_read", "items_create", "media_import", "file_read_text", "page_update", "table_sort"];
    for name in kept {
        assert!(draft_names.contains(&name), "{name} is a mood board tool");
    }
    let dropped = ["design_apply", "motion_apply", "composition_create", "keys_set", "layout_set", "frame_create"];
    for name in dropped {
        assert!(!draft_names.contains(&name), "{name} is not");
    }
    let size = |tools: &[Value]| Value::Array(tools.to_vec()).to_string().len();
    let (draft_count, all_count) = (draft_tools.len(), all_tools.len());
    assert!(draft_count < all_count && draft_count > 100, "{draft_count} of {all_count}");
    assert!(size(&draft_tools) * 10 < size(&all_tools) * 7, "the draft list is at most 70 % of the whole one");

    let init = |server: &mut fc_mcp::Server| {
        let reply = rpc(server, "initialize", serde_json::json!({ "protocolVersion": "2025-06-18" }));
        reply["result"]["instructions"].as_str().unwrap().to_owned()
    };
    let (full_text, draft_text) = (init(&mut all), init(&mut draft));
    assert!(full_text.contains("DESIGN (screens, UI)") && full_text.contains("MOTION (animate a Design frame)"));
    assert!(draft_text.contains("DRAFT (the mood board)"));
    assert!(!draft_text.contains("DESIGN (screens") && !draft_text.contains("MOTION (animate"), "{draft_text}");
}

#[test]
fn a_tool_that_is_not_listed_is_an_unknown_tool_when_called() {
    let (mut draft, _dir) = server_started_with(&["--toolset", "draft"]);
    let reply = rpc(&mut draft, "tools/call", serde_json::json!({ "name": "design_apply", "arguments": {} }));
    assert_eq!(reply["error"]["code"], -32602);
    assert!(reply["error"]["message"].as_str().unwrap().contains("unknown tool: design_apply"), "{reply}");
}

#[test]
fn only_tools_and_without_tools_narrow_the_list_by_name_prefix() {
    let arguments = ["--only-tools", "board_,workspace_tree", "--without-tools", "board_export,board_render"];
    let (mut server, _dir) = server_started_with(&arguments);
    let tools = listed(&mut server);
    let listed_names = names(&tools);
    assert!(listed_names.contains(&"board_read") && listed_names.contains(&"workspace_tree"));
    assert!(!listed_names.contains(&"board_export") && !listed_names.contains(&"board_render"));
    let is_asked_for = |name: &&str| name.starts_with("board_") || *name == "workspace_tree";
    assert!(listed_names.iter().all(is_asked_for), "{listed_names:?}");
    // The Design and Motion paragraphs are left out when their tools are.
    let reply = rpc(&mut server, "initialize", serde_json::json!({}));
    assert!(!reply["result"]["instructions"].as_str().unwrap().contains("DESIGN (screens"));
}

#[test]
fn bad_toolset_arguments_are_refused_with_what_to_use_instead() {
    let parse = |arguments: &[&str]| fc_mcp::parse_args(arguments.iter().map(|argument| (*argument).to_owned()));
    assert!(parse(&["--toolset", "design"]).unwrap_err().contains("use `all` or `draft`"));
    assert!(parse(&["--toolset"]).unwrap_err().contains("--toolset needs a name"));
    assert!(parse(&["--only-tools", " , "]).unwrap_err().contains("--only-tools:"));
    assert!(parse(&["--without-tools", "table_;kanban_"]).unwrap_err().contains("is not part of a tool name"));
    let repeated = ["--toolset", "draft", "--without-tools", "table_", "--without-tools", "kanban_"];
    let config = parse(&repeated).unwrap().unwrap();
    assert_eq!(config.tools.without, ["table_", "kanban_"], "the flag can be repeated");
}
