//! The file, audio and video tools over MCP: `file_import` (any file, like a drop), `file_export` and
//! `video_frame_grab`, checked in the saved workspace and the assets folder.

mod common;

use common::Session;
use fc_core::{ItemKind, MediaKind};
use serde_json::json;
use std::process::{Command, Stdio};

/// `base64` of a valid 1x1 RGBA PNG.
const PNG_1X1_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGMAAQAABQABDQottAAAAABJRU5ErkJggg==";

fn ids(outcome: &serde_json::Value) -> Vec<u64> {
    outcome["items"].as_array().unwrap().iter().map(|id| id.as_u64().unwrap()).collect()
}

#[test]
fn file_import_turns_each_file_into_the_card_a_drop_makes() {
    let mut session = Session::new();
    let board = session.project();
    let source = tempfile::tempdir().unwrap();
    let pdf = source.path().join("manor-pitch.pdf");
    std::fs::write(&pdf, b"%PDF-1.4 pitch").unwrap();
    let howl = source.path().join("Howl.mp3");
    std::fs::write(&howl, b"ID3 not really audio").unwrap();
    let files = json!([
        { "path": pdf.to_str().unwrap() },
        { "path": howl.to_str().unwrap() },
        { "base64": PNG_1X1_BASE64, "name": "dot.png" },
        { "path": source.path().join("missing.txt").to_str().unwrap() },
    ]);
    let outcome = session.ok("file_import", json!({ "board": board, "files": files }));
    let items = ids(&outcome);
    assert_eq!(items.len(), 3, "{outcome}");
    assert_eq!(outcome["skipped"][0]["name"], "missing.txt");

    let ItemKind::File(attachment) = session.item(board, items[0]).kind else { panic!("not a file card") };
    assert_eq!((attachment.file_name.as_str(), attachment.size_bytes), ("manor-pitch.pdf", 14));
    assert!(attachment.asset.is_some_and(|asset| asset.ends_with(".pdf")));
    let ItemKind::Audio(audio) = session.item(board, items[1]).kind else { panic!("not an audio card") };
    assert_eq!(audio.title, "Howl");
    assert!(matches!(session.item(board, items[2]).kind, ItemKind::Media { media: MediaKind::Image, .. }));
}

#[test]
fn file_import_into_a_placeholder_fills_it() {
    let mut session = Session::new();
    let board = session.project();
    let placeholder = session.create(board, json!({ "File": {} }));
    let file = json!({ "base64": "aGVsbG8=", "name": "notes.txt" });
    let args = json!({ "board": board, "item": placeholder, "files": [file.clone()] });
    assert_eq!(ids(&session.ok("file_import", args)), [placeholder]);
    assert_eq!(session.item_count(board), 1, "no new card");
    let ItemKind::File(attachment) = session.item(board, placeholder).kind else { panic!("not a file card") };
    assert_eq!((attachment.file_name.as_str(), attachment.size_bytes), ("notes.txt", 5));
    assert!(attachment.asset.is_some());

    let two_files = json!({ "board": board, "item": placeholder, "files": [file.clone(), file] });
    assert!(session.fail("file_import", two_files).contains("exactly one file"));
}

#[test]
fn file_import_into_an_audio_card_sets_its_sound_or_its_cover() {
    let mut session = Session::new();
    let board = session.project();
    let audio = session.create(board, json!({ "Audio": {} }));
    let sound = json!({ "base64": "UklGRg==", "name": "Rain.wav" });
    session.ok("file_import", json!({ "board": board, "item": audio, "files": [sound] }));
    let cover = json!({ "base64": PNG_1X1_BASE64, "name": "cover.png" });
    session.ok("file_import", json!({ "board": board, "item": audio, "files": [cover] }));
    assert_eq!(session.item_count(board), 1, "no new card");
    let ItemKind::Audio(card) = session.item(board, audio).kind else { panic!("not an audio card") };
    assert!(card.asset.is_some_and(|asset| asset.ends_with(".wav")));
    assert!(card.cover.is_some_and(|asset| asset.ends_with(".png")));
    assert_eq!(card.title, "Rain");

    let text = json!({ "base64": "aGVsbG8=", "name": "notes.txt" });
    let refused = session.fail("file_import", json!({ "board": board, "item": audio, "files": [text] }));
    assert!(refused.contains("sound file"), "{refused}");
}

#[test]
fn file_export_copies_the_file_out_and_never_overwrites() {
    let mut session = Session::new();
    let board = session.project();
    let file = json!({ "base64": "aGVsbG8=", "name": "notes.txt" });
    let card = ids(&session.ok("file_import", json!({ "board": board, "files": [file] })))[0];
    let out = tempfile::tempdir().unwrap();
    let target = out.path().join("copy.txt");
    session.ok("file_export", json!({ "board": board, "item": card, "path": target.to_str().unwrap() }));
    assert_eq!(std::fs::read(&target).unwrap(), b"hello");
    let again = json!({ "board": board, "item": card, "path": target.to_str().unwrap() });
    assert!(session.fail("file_export", again).contains("can't write"));

    let placeholder = session.create(board, json!({ "File": {} }));
    let empty = json!({ "board": board, "item": placeholder, "path": out.path().join("x").to_str().unwrap() });
    assert!(session.fail("file_export", empty).contains("empty"));
}

fn has_ffmpeg() -> bool {
    let status = Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status();
    status.is_ok_and(|status| status.success())
}

#[test]
fn video_frame_grab_adds_a_linked_image_next_to_the_video() {
    if !has_ffmpeg() {
        eprintln!("skipping: ffmpeg not installed");
        return;
    }
    let source = tempfile::tempdir().unwrap();
    let clip = source.path().join("clip.mp4");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=10", "-t", "1"])
        .args(["-pix_fmt", "yuv420p"])
        .arg(&clip)
        .status()
        .unwrap();
    assert!(made.success());

    let mut session = Session::new();
    let board = session.project();
    let import = json!({ "board": board, "files": [{ "path": clip.to_str().unwrap() }] });
    let video = ids(&session.ok("media_import", import))[0];
    let outcome = session.ok("video_frame_grab", json!({ "board": board, "item": video, "at_ms": 500 }));
    let frame = ids(&outcome)[0];
    let item = session.item(board, frame);
    assert!(matches!(item.kind, ItemKind::Media { media: MediaKind::Image, .. }));
    assert_eq!(item.name, "clip.mp4 · 0:00.5");
    assert_eq!(outcome["links"].as_array().unwrap().len(), 1);
    let past_the_end = json!({ "board": board, "item": video, "at_ms": 60_000 });
    assert!(session.fail("video_frame_grab", past_the_end).contains("no frame"));
}
