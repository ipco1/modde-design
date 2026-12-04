//! Handler-level tests: JSON-RPC messages in, JSON-RPC messages out, against a temp project folder.

use fc_core::wall;
use fc_core::{ItemKind, MediaKind, project, v2};
use fc_mcp::{NOT_RUNNING, Server};
use serde_json::{Value, json};
use std::path::Path;

/// A valid 1x1 RGBA PNG.
const PNG_1X1: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

const ALL_TOOLS: &[&str] = &[
    "project_create", "board_create", "board_rename", "board_delete", "board_move", "item_create", "path_create",
    "item_update", "item_transform", "items_move", "item_style", "items_duplicate", "items_delete", "items_reorder",
    "wall_insert", "wall_detach", "link_create", "link_update", "link_delete", "key_set", "key_remove",
    "workspace_tree", "board_read", "board_search", "history_undo", "history_redo", "history_checkpoint",
    "media_import", "board_open", "selection_set", "view_set", "app_status",
    "link_open",
    "document_tabs",
    // Project fields, board settings, lines.
    "project_update", "project_color_create", "project_color_update", "project_font_create", "board_update",
    "line_create", "link_style", "link_reconnect",
    // Projects dashboard: duplicate, list, where the user left each project.
    "project_duplicate", "project_list", "view_state_read", "recent_remove",
    // Moving items between boards, locking, arranging.
    "board_move_items", "items_lock", "arrange_align",
    // Copy and paste, synced copies.
    "items_copy", "items_paste", "items_paste_text", "items_paste_style", "items_synced_copy", "items_unsync",
    "items_design_paste", "items_copy_properties", "items_paste_properties",
    // Create next, scale together, same size, find by kind or label.
    "place_next", "place_scale", "place_match_size", "items_find",
    // Board duplicate, info and icon image.
    "board_duplicate", "board_info", "board_icon_suggest", "board_icon_upload",
    // Arranging: distribute, layouts, swap, make room, wrap, bulk connect, convert.
    "arrange_distribute", "arrange_layout", "arrange_swap", "arrange_make_room", "arrange_wrap", "arrange_connect",
    "design_selection_find",
    "arrange_tidy", "arrange_smart_reflow",
    "arrange_smart_read",
    "arrange_disconnect", "arrange_convert",
    // Item kinds.
    "page_update", "bookmark_update", "map_update", "file_update", "image_stack_create", "image_stack_split",
    "image_stack_reorder", "image_stack_pull",
    "image_crop", "image_adjust", "image_replace", "image_remove_background", "image_info", "project_images",
    "swatch_update", "font_update",
    "swatch_create", "swatch_palette_from_image", "font_import", "font_system_list", "font_search", "project_font_embed",
    "todo_update", "todo_task_add", "todo_task_update", "todo_task_delete", "todo_task_move", "todo_clear_done",
    "todo_task_transfer", "todo_suggest_title",
    "table_update", "table_column_add", "table_column_update", "table_column_delete", "table_column_move",
    "table_row_add", "table_row_delete", "table_row_move", "table_cell_set",
    "table_cells_style", "table_merge", "table_split", "table_sort", "table_filter_set", "table_row_page_create",
    "table_row_page_attach", "table_csv_import", "table_csv_export",
    "kanban_update", "kanban_column_add", "kanban_column_update", "kanban_column_delete", "kanban_column_move",
    "kanban_ticket_add", "kanban_ticket_update", "kanban_ticket_move", "kanban_ticket_delete",
    "kanban_ticket_detach", "kanban_ticket_attach",
    "drawing_stroke_add", "drawing_strokes_erase", "drawing_erase", "drawing_update",
    "comment_add", "comment_edit", "comment_delete", "comment_resolve", "comment_start", "comment_anchor", "comment_list",
    "comment_react", "comment_attach", "comment_read", "comment_move", "comment_delete_thread",
    "audio_update",
    // Web: URLs, link and map previews.
    "url_add", "bookmark_preview_fetch", "map_preview_fetch",
    // The image bank (DR15.4).
    "image_bank_search", "image_bank_add",
    // Rich text by structure.
    "rich_text_check_toggle", "rich_text_fold_toggle", "rich_text_read",
    // Files, video frames.
    "file_import", "document_import", "notion_import", "file_export", "video_frame_grab",
    // Page editor reads and the live editor.
    "page_read", "page_export", "page_open",
    // The people list (assignees, mentions).
    "people_add", "people_rename", "people_remove",
    // Search (DR12).
    "search", "item_describe", "search_open",
    // Organisation: labels, the Unsorted tray, reactions, favourites.
    "label_create", "label_update", "label_delete", "label_assign", "label_unassign", "label_pack_add",
    "label_usage", "label_items", "tray_send", "tray_place", "tray_add", "tray_clip", "tray_read", "reaction_set",
    "favourite_add",
    "favourite_remove", "favourite_list",
    // Draft local, track K: delete from the tray, reorder favourites.
    "tray_delete", "favourite_move",
    // Trash.
    "trash_list", "trash_restore", "trash_delete", "trash_empty",
    // Branches (I6): make, review, update, merge, settle conflicts, manage.
    "branch_create", "branch_list", "branch_review", "branch_update", "branch_merge", "branch_resolve",
    "branch_cancel", "branch_rename", "branch_archive", "branch_delete",
    // Undo per author and the version history.
    "history_list", "history_transaction_undo",
    "version_list", "version_save", "version_compare", "version_restore", "version_delete",
    "version_duplicate", "version_rename",
    "task_update", "task_assign_new", "task_link", "task_unlink", "task_list",
    // Templates and guides.
    "template_save", "template_apply", "template_update", "template_delete", "template_suggestions_set",
    "template_list", "template_read", "guide_create", "guide_step_add", "guide_step_update", "guide_flip_all",
    "guide_read",
    // Design: frames, layers, SVG export.
    "frame_create", "frame_update", "layer_hide", "layer_move", "export_svg",
    "free_wall_create", "free_wall_collapse", "free_wall_update", "free_wall_theme", "zone_move",
    "present", "board_export", "project_export", "project_import", "project_import_sample", "board_card_remove", "board_copy_items",
    "prefs_set",
    "playhead_set",
    "shortcut_preset_save",
    "collab_share_start",
    "collab_join",
    "collab_leave",
    "collab_status",
    "collab_members_list",
    "collab_member_role_set",
    "collab_member_remove",
    "collab_invite_link_create",
    "collab_invite_link_revoke",
    "collab_presence_list",
    "collab_host_start",
    "collab_host_stop",
    // Draft partials, track E: a design space's preview, an image with its drawings baked in.
    "space_preview_read", "image_export",
    // The design spaces of a project and how many cards show each (DR5.21.15).
    "space_list",
    // Draft, track C: pages as documents, a video in a page.
    "pages_export", "page_video_insert",
    "text_typography", "layout_set", "layout_remove", "layout_child", "layout_wrap",
    "ruler_guide_add", "ruler_guide_move", "ruler_guide_remove",
    "group_create", "group_ungroup", "polygon_update", "paint_update", "paint_replace_color", "selection_colors_read", "vector_edit", "vector_flatten", "vector_boolean",
    "vector_outline", "vector_cut",
    // Design v2: the node tree, checks, renders, icons and variables.
    "design_apply", "design_move", "design_read", "design_check", "component_instances", "design_render", "design_guide",
    "icon_search",
    "variables_set", "variables_mode_set", "variables_replace_font", "variables_read", "moodboard_read",
    // Design colour picker and tokens: a variable from a colour, variables as CSS.
    "variables_from_color", "variables_css", "variables_duplicate", "variables_import_css",
    "design_page_create", "design_page_rename", "design_page_move", "design_page_set_separator", "design_pages_read",
    "design_page_import", "design_import",
    // Design output: code hand-off.
    "design_export_code", "design_export_assets", "frame_exports", "frame_export_files",
    // Motion: compositions, styles, keys, layer timing, reads and frame renders.
    "motion_apply", "composition_create", "composition_update", "composition_delete", "composition_nest",
    "composition_duplicate", "layers_precompose", "animation_style_apply",
    "keys_set", "keys_move", "keys_scale", "keys_remove", "keys_paste", "keys_interpolation_set", "keys_length_set",
    "keys_quantize", "motion_path_set", "motion_path_draw", "variant_transition", "layer_timing_update", "layer_update", "layer_anchor_set", "layers_stagger",
    "layers_sequence", "timeline_read",
    // Motion: reverse keys, duplicate layers.
    "keys_reverse", "layers_duplicate", "layers_split",
    "composition_list", "keys_copy", "composition_pose_read",
    "composition_frame_render", "motion_guide", "render_queue_add", "render_queue_remove", "composition_export",
    "render_queue_render", "frame_send_to_draft",
    // Motion: markers, the work area and a render queue item's range (MOA13).
    "marker_add", "marker_update", "marker_delete", "work_area_set", "render_queue_update",
    // Motion output: reorder, duplicate, and steer a render run (MO23.5, MO23.6).
    "render_queue_move", "render_queue_duplicate", "render_queue_status", "render_queue_stop", "render_queue_pause",
    // Motion output P1: output templates and the render log (MO22.7, MO23.6.1).
    "render_template_save", "render_template_delete", "render_template_default", "render_queue_log",
    // Motion timeline interaction: the time grid keys land on.
    "time_grid_set",
    // Motion: morph, gradient stops, property links and saved styles (MO17, MO19.1, MO15.3-4).
    "shape_key_set", "shape_keys_remove", "stops_key_set", "stops_keys_remove", "link_set", "link_remove",
    "saved_style_save", "saved_style_apply", "saved_style_delete", "saved_style_detach",
    // Agent tools for Draft: batch create, free space, page sections, pictures for agents that see (DR16).
    "items_create", "place_find_space", "page_section_replace", "image_view", "board_render",
    // Navigation and documents outside boards (DR2.3.5, DR5.3.8): a document in the project tree, an fc:// link.
    "project_page_create",
    // Draft track F: templates, slides, synced copy, preferences, calendar.
    "template_suggest", "items_sync",
    // Agent tools for Draft: read a file's text, how to work on a Draft board.
    "file_read_text", "draft_guide",
    // Motion curves: a key's speed and influence, and its segment as CSS (MO12.2, MO12.3, MO11.3.1).
    "keys_velocity_read",
];

struct T {
    _dir: tempfile::TempDir,
    s: Server,
    next: u64,
}

impl T {
    fn new() -> T {
        let dir = tempfile::tempdir().unwrap();
        let s = Server::new(dir.path().join("proj"), true);
        T { _dir: dir, s, next: 1 }
    }

    fn root(&self) -> &Path {
        self.s.root()
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        let r = self.s.handle(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).expect("a reply");
        assert_eq!(r["jsonrpc"], "2.0");
        assert_eq!(r["id"], id);
        r
    }

    /// The `CallToolResult` of a tool call.
    fn call(&mut self, name: &str, args: Value) -> Value {
        let r = self.rpc("tools/call", json!({ "name": name, "arguments": args }));
        assert!(r.get("error").is_none(), "{r}");
        let res = r["result"].clone();
        assert!(res["structuredContent"].is_object(), "{res}");
        assert_eq!(res["content"][0]["type"], "text");
        res
    }

    /// `structuredContent` of a call that must succeed.
    fn ok(&mut self, name: &str, args: Value) -> Value {
        let res = self.call(name, args.clone());
        assert_eq!(res["isError"], false, "{name} {args}: {res}");
        let text: Value = serde_json::from_str(res["content"][0]["text"].as_str().unwrap()).unwrap();
        let sc = res["structuredContent"].clone();
        assert!(text == sc || sc["result"] == text, "text and structuredContent agree");
        sc
    }

    /// Error text of a call that must fail.
    fn fail(&mut self, name: &str, args: Value) -> String {
        let res = self.call(name, args);
        assert_eq!(res["isError"], true, "{res}");
        res["content"][0]["text"].as_str().unwrap().to_owned()
    }

    /// Creates a project as its own undo step (the turn ends right after it).
    fn project(&mut self) -> u64 {
        let project = self.ok("project_create", json!({ "name": "Manor" }))["boards"][0].as_u64().unwrap();
        self.ok("history_checkpoint", json!({}));
        project
    }
}

fn id(v: &Value) -> u64 {
    v.as_u64().unwrap_or_else(|| panic!("not an id: {v}"))
}

#[test]
fn initialize_negotiates_the_version() {
    let mut t = T::new();
    let r = t.rpc("initialize", json!({ "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } }));
    let res = &r["result"];
    assert_eq!(res["protocolVersion"], "2025-03-26");
    assert_eq!(res["capabilities"], json!({ "tools": { "listChanged": false } }));
    assert_eq!(res["serverInfo"]["name"], "frankencanvas");
    assert_eq!(res["serverInfo"]["version"], fc_mcp::VERSION);
    assert!(fc_mcp::VERSION.starts_with(env!("CARGO_PKG_VERSION")));
    assert!(res["instructions"].as_str().unwrap().contains("centers"));
    assert_eq!(t.rpc("initialize", json!({ "protocolVersion": "1999-01-01" }))["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(t.rpc("ping", json!({}))["result"], json!({}));
}

#[test]
fn tools_list_has_every_tool_with_an_object_schema() {
    let mut t = T::new();
    let r = t.rpc("tools/list", json!({}));
    let tools = r["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for n in ALL_TOOLS {
        assert!(names.contains(n), "missing tool {n}");
    }
    assert_eq!(names.len(), ALL_TOOLS.len(), "{names:?}");
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'), "{name}");
        assert!(!tool["description"].as_str().unwrap().is_empty(), "{name}");
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object", "{name}: {schema}");
        assert!(schema["properties"].is_object(), "{name}");
        // Every $ref must point into this schema's own $defs.
        let text = schema.to_string();
        for r in text.split("\"$ref\":\"").skip(1) {
            let target = r.split('"').next().unwrap();
            let def = target.strip_prefix("#/$defs/").unwrap_or_else(|| panic!("{name}: odd $ref {target}"));
            assert!(schema["$defs"][def].is_object(), "{name}: dangling $ref {target}");
        }
    }
}

#[test]
fn every_command_variant_has_a_tool() {
    // Read the `type` tags (and the `op` tags of kind commands) from Command's own schema, so a new
    // variant without a tool fails here too. A kind command's tool is `<type>_<op>`.
    let schema = serde_json::to_value(schemars::schema_for!(fc_core::Command)).unwrap();
    let tag = |branch: &Value, key: &str| branch["properties"][key]["const"].as_str().map(str::to_owned);
    let mut expected = Vec::new();
    for branch in schema["oneOf"].as_array().unwrap() {
        let kind = tag(branch, "type").unwrap_or_else(|| panic!("no type tag: {branch}"));
        let def = branch["$ref"].as_str().and_then(|r| r.strip_prefix("#/$defs/")).unwrap_or_default();
        match schema["$defs"][def]["oneOf"].as_array() {
            Some(ops) => expected.extend(ops.iter().map(|op| format!("{kind}_{}", tag(op, "op").unwrap()))),
            None => expected.push(kind),
        }
    }
    assert!(expected.len() >= 68, "{expected:?}");
    let names = T::new().s.tool_names();
    for name in expected {
        assert!(names.contains(&name.as_str()), "command `{name}` has no MCP tool");
    }
}

#[test]
fn project_board_and_read_round_trip_through_disk() {
    let mut t = T::new();
    let p = t.project();
    let out = t.ok("board_create", json!({ "parent": p, "name": "Cellar" }));
    let (child, card) = (id(&out["boards"][0]), id(&out["items"][0]));
    let view = t.ok("board_read", json!({ "board": p }));
    let items = view["items"].as_array().unwrap();
    assert!(items.iter().any(|i| i["id"] == card && i["kind"] == json!({ "BoardRef": { "board": child } })), "{view}");
    assert_eq!(view["path"][0]["name"], "Manor");

    let tree = t.ok("workspace_tree", json!({}));
    assert_eq!(tree["result"][0]["children"][0]["name"], "Cellar");
    assert_eq!(t.ok("board_search", json!({ "query": "cell" }))["result"][0]["id"], child);

    // Saved on disk, lock released.
    let ws = project::load(t.root()).unwrap().unwrap();
    assert_eq!(ws.board(child).unwrap().name, "Cellar");
    assert!(!t.root().join(".lock").exists());

    t.ok("board_rename", json!({ "board": child, "name": "Crypt" }));
    assert_eq!(project::load(t.root()).unwrap().unwrap().board(child).unwrap().name, "Crypt");
}

#[test]
fn board_create_refuses_a_folder_and_does_not_offer_one() {
    let mut t = T::new();
    let p = t.project();
    let error = t.fail("board_create", json!({ "parent": p, "name": "Refs", "kind": "Folder" }));
    assert!(error.contains("folders are not created"), "{error}");
    assert!(t.ok("workspace_tree", json!({}))["result"][0]["children"].as_array().is_none_or(|kids| kids.is_empty()));
    // The schema an agent reads lists the kinds it may use, and Folder is not one of them.
    let listed = t.rpc("tools/list", json!({}));
    let tool = listed["result"]["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "board_create").unwrap();
    let schema = tool["inputSchema"].to_string();
    assert!(schema.contains("Design"), "{schema}");
    assert!(!schema.contains("Folder"), "{schema}");
    // A board is still made.
    t.ok("board_create", json!({ "parent": p, "name": "Refs", "kind": "Board" }));
}

#[test]
fn bad_input_is_a_tool_error_not_a_crash() {
    let mut t = T::new();
    assert!(t.fail("board_read", json!({ "board": 42 })).contains("does not exist"));
    assert!(t.fail("board_create", json!({ "parent": 42, "name": "x" })).contains("board 42 does not exist"));
    assert!(t.fail("item_create", json!({ "board": 42, "kind": "Ellipse" })).contains("does not exist"));
    assert!(t.fail("board_create", json!({ "name": "no parent" })).contains("invalid arguments"));
    assert!(t.fail("item_create", json!({ "board": "one", "kind": 5 })).contains("invalid arguments"));
    // Nothing was written for failed calls.
    assert!(project::load(t.root()).unwrap().is_none());
}

#[test]
fn note_into_a_wall() {
    let mut t = T::new();
    let p = t.project();
    let w = id(&t.ok("item_create", json!({ "board": p, "kind": { "Wall": { "title": "Refs" } }, "pos": { "x": 0, "y": 0 } }))["items"][0]);
    let a = id(&t.ok("item_create", json!({ "board": p, "kind": { "Note": { "text": "a" } }, "wall": w }))["items"][0]);
    let b = id(&t.ok("item_create", json!({ "board": p, "kind": { "Note": { "text": "b" } }, "wall": w, "index": 0 }))["items"][0]);
    let view = t.ok("board_read", json!({ "board": p }));
    let wv = view["walls"].as_array().unwrap().iter().find(|x| x["wall"] == w).unwrap().clone();
    assert_eq!(wv["cards"], json!([b, a]));
    let ws = project::load(t.root()).unwrap().unwrap();
    assert_eq!(wall::children(&ws.board(p).unwrap().doc, w), vec![b, a]);
    // A note is not a wall.
    assert!(t.fail("item_create", json!({ "board": p, "kind": { "Note": { "text": "c" } }, "wall": a })).contains("not a wall"));
}

#[test]
fn media_import_copies_assets_and_creates_media_cards() {
    let mut t = T::new();
    let p = t.project();
    let src = tempfile::tempdir().unwrap();
    let png = src.path().join("dot.png");
    std::fs::write(&png, PNG_1X1).unwrap();
    let txt = src.path().join("notes.txt");
    std::fs::write(&txt, "boo").unwrap();
    let b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGMAAQAABQABDQottAAAAABJRU5ErkJggg==";

    let out = t.ok(
        "media_import",
        json!({ "board": p, "at": { "x": 1000, "y": 0 }, "files": [
            { "path": png.to_str().unwrap() },
            { "base64": b64, "name": "pasted.png" },
            { "path": txt.to_str().unwrap() },
            { "path": src.path().join("missing.gif").to_str().unwrap() },
        ] }),
    );
    let items: Vec<u64> = out["items"].as_array().unwrap().iter().map(id).collect();
    assert_eq!(items.len(), 2, "{out}");
    let skipped = out["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 2, "{out}");
    assert_eq!(skipped[0]["name"], "notes.txt");
    assert!(skipped[0]["reason"].as_str().unwrap().contains("not an image"));

    let ws = project::load(t.root()).unwrap().unwrap();
    let doc = &ws.board(p).unwrap().doc;
    let first = doc.item(items[0]).unwrap();
    let ItemKind::Media { asset, media } = &first.kind else { panic!("{:?}", first.kind) };
    assert_eq!((*media, first.caption.as_str()), (MediaKind::Image, ""));
    assert_eq!(first.name, "dot.png");
    assert_eq!(first.transform.size, v2(280.0, 280.0), "1x1 → square card");
    // Two cards → 2 columns centered on `at`.
    assert_eq!(first.transform.pos, v2(1000.0 - 148.0, 0.0));
    assert_eq!(doc.item(items[1]).unwrap().transform.pos, v2(1000.0 + 148.0, 0.0));
    assert_eq!(doc.item(items[1]).unwrap().name, "pasted.png");
    let copied = project::assets_dir(t.root()).join(asset);
    assert_eq!(std::fs::read(copied).unwrap(), PNG_1X1);
    // Identical content is stored once.
    assert_eq!(std::fs::read_dir(project::assets_dir(t.root())).unwrap().count(), 1);

    // One undo step for the whole import.
    t.ok("history_undo", json!({}));
    let ws = project::load(t.root()).unwrap().unwrap();
    assert!(ws.board(p).unwrap().doc.items.iter().all(|i| !matches!(i.kind, ItemKind::Media { .. })));
}

#[test]
fn media_import_into_a_wall_and_bad_targets() {
    let mut t = T::new();
    let p = t.project();
    let w = id(&t.ok("item_create", json!({ "board": p, "kind": { "Wall": { "title": "Mood" } } }))["items"][0]);
    let b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGMAAQAABQABDQottAAAAABJRU5ErkJggg";
    let out = t.ok("media_import", json!({ "board": p, "wall": w, "files": [{ "base64": b64, "name": "a.png" }, { "base64": b64, "name": "b.png" }] }));
    let items: Vec<u64> = out["items"].as_array().unwrap().iter().map(id).collect();
    let ws = project::load(t.root()).unwrap().unwrap();
    assert_eq!(wall::children(&ws.board(p).unwrap().doc, w), items);

    assert!(t.fail("media_import", json!({ "board": 99, "files": [{ "base64": b64, "name": "a.png" }] })).contains("does not exist"));
    assert!(t.fail("media_import", json!({ "board": p, "wall": items[0], "files": [{ "base64": b64, "name": "a.png" }] })).contains("not a wall"));
    assert!(t.fail("media_import", json!({ "board": p, "files": [] })).contains("empty"));
    assert!(t.fail("media_import", json!({ "board": p, "files": [{ "base64": "!!", "name": "x.png" }] })).contains("nothing imported"));
}

#[test]
fn undo_redo_and_external_changes() {
    let mut t = T::new();
    let p = t.project();
    let n = id(&t.ok("item_create", json!({ "board": p, "kind": { "Note": { "text": "boo" } } }))["items"][0]);
    let has_note = |root: &Path| project::load(root).unwrap().unwrap().board(p).unwrap().doc.item(n).is_some();
    assert!(has_note(t.root()));
    assert!(t.ok("history_undo", json!({}))["reverted"].as_u64().unwrap() > 0);
    assert!(!has_note(t.root()));
    assert!(t.ok("history_redo", json!({}))["reverted"].as_u64().unwrap() > 0);
    assert!(has_note(t.root()));
    assert_eq!(t.ok("history_redo", json!({}))["reverted"], 0, "nothing to redo");

    // Someone else (the app) saved the project: we reload it and forget our undo steps.
    let mut ws = project::load(t.root()).unwrap().unwrap();
    ws.rename(p, "Edited elsewhere, with a longer name");
    project::save(t.root(), &ws).unwrap();
    assert_eq!(t.ok("history_undo", json!({}))["reverted"], 0);
    assert_eq!(t.ok("workspace_tree", json!({}))["result"][0]["name"], "Edited elsewhere, with a longer name");
}

#[test]
fn live_only_tools_fail_offline() {
    let mut t = T::new();
    let p = t.project();
    assert_eq!(t.fail("board_open", json!({ "board": p })), NOT_RUNNING);
    assert_eq!(t.fail("selection_set", json!({ "board": p, "items": [] })), NOT_RUNNING);
    assert_eq!(t.fail("view_set", json!({ "fit": true })), NOT_RUNNING);
    assert_eq!(t.fail("app_status", json!({})), NOT_RUNNING);
}

#[test]
fn without_a_running_app_the_server_falls_back_to_offline() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Server::new(dir.path().to_path_buf(), false);
    let r = s.handle(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "project_create", "arguments": { "name": "P" } } })).unwrap();
    assert_eq!(r["result"]["isError"], false, "{r}");
    assert!(project::load(dir.path()).unwrap().is_some());
}

#[test]
fn protocol_errors() {
    let mut t = T::new();
    assert_eq!(t.rpc("resources/read", json!({}))["error"]["code"], -32601);
    assert_eq!(t.rpc("tools/call", json!({ "name": "nope" }))["error"]["code"], -32602);
    assert_eq!(t.rpc("tools/call", json!({}))["error"]["code"], -32602);
    assert_eq!(t.rpc("tools/call", json!({ "name": "workspace_tree", "arguments": [1] }))["error"]["code"], -32602);
    // Missing `arguments` is fine for tools without required args.
    assert_eq!(t.rpc("tools/call", json!({ "name": "workspace_tree" }))["result"]["isError"], false);
    // Notifications and stray responses get no reply.
    assert!(t.s.handle(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    assert!(t.s.handle(json!({ "jsonrpc": "2.0", "id": 9, "result": {} })).is_none());
    // Bad JSON and non-objects.
    let r: Value = serde_json::from_str(&t.s.handle_line("{nope").unwrap()).unwrap();
    assert_eq!(r["error"]["code"], -32700);
    assert_eq!(t.s.handle(json!(7)).unwrap()["error"]["code"], -32600);
    assert!(t.s.handle_line("   ").is_none());
}

#[test]
fn cli_args() {
    use fc_mcp::parse_args;
    let a = |v: &[&str]| parse_args(v.iter().map(|s| s.to_string()));
    let c = a(&["--project", "/x/p", "--offline"]).unwrap().unwrap();
    assert_eq!((c.root.to_str().unwrap(), c.force_offline), ("/x/p", true));
    let home = fc_mcp::media::home_dir().expect("a home folder: HOME, or USERPROFILE on Windows");
    assert_eq!(a(&["--project=~/fc"]).unwrap().unwrap().root, home.join("fc"));
    assert_eq!(a(&[]).unwrap().unwrap().root, project::default_root());
    assert!(a(&["--help"]).unwrap().is_none());
    assert!(a(&["--bogus"]).is_err());
    assert!(a(&["--project"]).is_err());
}

/// A fake app on the live socket: checks that tools map onto the right `Request`s.
#[cfg(unix)]
#[test]
fn live_mode_forwards_requests_to_the_app() {
    use fc_core::remote::{Request, Response, Status, ViewCommand, socket_path};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let listener = UnixListener::bind(socket_path(&root)).unwrap();
    let app = std::thread::spawn(move || {
        let mut seen = Vec::new();
        for stream in listener.incoming().take(6) {
            let mut s = stream.unwrap();
            let mut line = String::new();
            BufReader::new(&s).read_line(&mut line).unwrap();
            let req: Request = serde_json::from_str(&line).unwrap();
            let resp = match &req {
                Request::Apply { .. } => Response::ok(json!({ "boards": [7], "items": [3] })),
                Request::Status => Response::ok(Status {
                    editing_locked: false,
                    current_board: 1,
                    selection: vec![3],
                    zoom: 1.0,
                    theme: Default::default(),
                    interface_hidden: false,
                    viewing_version: None,
                    motion_viewer: None,
                }),
                Request::View { .. } => Response::ok(json!({})),
                Request::UndoOwn { .. } => Response::err("nothing to undo"),
                Request::RedoOwn { .. } => Response::ok(()),
                Request::Tree => Response::ok(json!([])),
                _ => Response::err("unexpected"),
            };
            writeln!(s, "{}", serde_json::to_string(&resp).unwrap()).unwrap();
            seen.push(req);
        }
        seen
    });

    let mut s = Server::new(root.clone(), false);
    let mut call = |name: &str, args: Value| {
        s.handle(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } })).unwrap()["result"].clone()
    };
    let r = call("board_create", json!({ "parent": 1, "name": "Live" }));
    assert_eq!(r["structuredContent"], json!({ "boards": [7], "items": [3] }));
    let r = call("app_status", json!({}));
    assert_eq!(r["structuredContent"]["selection"], json!([3]));
    assert_eq!(call("view_set", json!({ "fit": true }))["isError"], false);
    let r = call("history_undo", json!({}));
    assert_eq!((r["isError"].clone(), r["content"][0]["text"].clone()), (json!(true), json!("nothing to undo")));
    assert_eq!(call("workspace_tree", json!({}))["structuredContent"], json!({ "result": [] }));
    assert_eq!(call("history_redo", json!({}))["structuredContent"], json!({ "changed": false, "reverted": 0 }));

    let seen = app.join().unwrap();
    assert!(matches!(&seen[0], Request::Apply { command: fc_core::Command::BoardCreate(c), .. } if c.name == "Live" && c.parent == 1));
    assert!(matches!(&seen[0], Request::Apply { agent: Some(turn), .. } if turn.client == "mcp-client"), "{:?}", seen[0]);
    assert_eq!(seen[1], Request::Status);
    assert!(matches!(&seen[2], Request::View { view: ViewCommand::ViewSet(v) } if v.fit));
    assert_eq!(seen[3], Request::UndoOwn { client: "mcp-client".into() });
    assert_eq!(seen[4], Request::Tree);
    assert_eq!(seen[5], Request::RedoOwn { client: "mcp-client".into() });
    // Live mode never touches the project file.
    assert!(project::load(&root).unwrap().is_none());
}
