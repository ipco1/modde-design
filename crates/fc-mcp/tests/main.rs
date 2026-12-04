//! Every fc-mcp integration test in one binary: one link instead of one per file, and the files' tests run in
//! parallel instead of one binary after another. Each `tests/<name>.rs` stays where it was, as a module here, so
//! run one file with `cargo test -p fc-mcp --test tools <name>::`.
//!
//! `autotests = false` in Cargo.toml, so a new file runs only once it is listed below; the last test checks that.

mod common;
mod agent_draft_tools;
mod area_tools;
mod batch_create;
mod board_render;
mod board_tools;
mod branch_tools;
mod clip_host;
mod collab_tools;
mod component_authoring;
mod component_rebuild;
mod component_slots;
mod component_tools;
mod connectors_drawing;
mod core_tools;
mod design_bulk_tools;
mod design_corners_tools;
mod design_strokes_tools;
mod design_export_react_assets_tools;
mod design_import_layers_tools;
mod design_import_tools;
mod design_pages;
mod design_rich_text;
mod design_selection_bulk;
mod design_selection_colors;
mod design_smart_reflow;
mod design_text_styles;
mod design_tools;
mod design_tree_tools;
mod document_tools;
mod draft_f_tools;
mod draft_i_tools;
mod draft_mcp_tools;
mod file_video_audio;
mod font_tools;
mod handler;
mod history_tools;
mod host_schemas;
mod items_tools;
mod kind_tools;
mod kinds;
mod layout_flow_tools;
mod layout_tools;
mod live_and_paging;
mod moodboard_tools;
mod motion_anchor_tools;
mod motion_comments;
mod motion_layer_tools;
mod motion_looks_tools;
mod motion_output_p1;
mod motion_timeline_interaction;
mod motion_tools;
mod motion_view;
mod motion_viewer;
mod navigation_tools;
mod notion_tools;
mod organisation_tools;
mod page_comment;
mod page_export_tools;
mod place_tools;
mod project_tools;
mod projection_depth;
mod readme_prompts;
mod rich_text_tools;
mod search_tools;
mod shape_tools;
mod space_preview_tools;
mod stdio;
mod swatch_font;
mod table_tools;
mod task_tools;
mod template_tools;
mod todo_tools;
mod trash_tools;
mod tray_clip_tools;
mod variables_tokens;
mod vector_tools;
mod view;
mod web_tools;

#[test]
fn every_test_file_is_a_module_here() {
    let this = include_str!("main.rs");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let missing: Vec<String> = std::fs::read_dir(&dir)
        .expect("the tests folder")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|file| file.strip_suffix(".rs").map(str::to_owned))
        .filter(|name| name != "main" && !this.contains(&format!("\nmod {name};\n")))
        .collect();
    assert!(missing.is_empty(), "add `mod <name>;` to tests/main.rs for: {missing:?}");
}
