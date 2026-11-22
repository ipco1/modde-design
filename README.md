<img src="assets/icon.svg" width="64" height="64" alt="">

# Frankencanvas (kiroween1)

Un Frankenstein para la Kiroween: **Milanote + Storyflow + Pen + Motion básico** cosidos en un solo canvas infinito, escrito en Rust.

| Órgano | Qué aporta | Herramientas |
| --- | --- | --- |
| Milanote | Notas tipo post-it que crecen con el texto, flechas entre tarjetas | Note `N`, Connect `C` |
| Storyflow | Escenas conectadas por elecciones, preview jugable | Scene `S`, Connect `C`, ▶ Play story |
| Pen | Rectángulos, elipses, texto, pluma bezier, resize/rotate con handles | `R`, `O`, `T`, `P` |
| Motion | Keyframes de X, Y, rotación, escala, opacidad con easing y timeline | ◆ en el inspector, ⏺ Record, `K` |

## Ejecutar

```bash
cargo run --release -p fc-app               # abre el tablero demo
cargo run --release -p fc-app -- mi.frank.json   # abre/crea un archivo
```

## Estructura

```
crates/
  fc-core/   modelo de documento sin dependencias de UI (serde)
    model.rs     items, links, hit-testing, paths
    motion.rs    tracks, keyframes, easing
    history.rs   undo/redo por snapshots
  fc-app/    app de escritorio con egui/eframe
    canvas.rs    cámara, render, herramientas
    inspector.rs panel derecho
    timeline.rs  panel de Motion
    story.rs     preview de Storyflow
    demo.rs      tablero de ejemplo
```

`fc-core` no conoce egui. Si más adelante queremos GPUI, solo se reescribe `fc-app`.

## Atajos

`V` select · `H` hand · `Space` play/pausa · `Home` rebobinar · `F` encuadrar · `K` keyframe de la selección ·
`Del` borrar · `Ctrl+D` duplicar · `Ctrl+Z` / `Ctrl+Shift+Z` deshacer/rehacer · `Ctrl+S` guardar · `Ctrl+O` abrir ·
botón central o scroll para mover el canvas · `Ctrl+scroll` zoom · click derecho para el menú contextual.

## Limitaciones conocidas

- Los paths cerrados no convexos se rellenan mal (el teselador de egui solo rellena polígonos convexos). Se puede arreglar con `lyon`.
- Todavía no hay imágenes, tableros anidados, grupos ni exportación de video/GIF.
