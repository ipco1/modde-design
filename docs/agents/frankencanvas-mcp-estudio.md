# Frankencanvas MCP vs Pencil MCP — estudio de una sesión real de diseño

**Fecha:** 2026-11-27 · **Fuente:** una sesión de trabajo con Claude Code (chat + todas las llamadas a herramientas)
**Objetivo:** entender por qué la misma pantalla salió mucho mejor en Pencil que en Frankencanvas, separar lo que es
culpa de la herramienta de lo que fueron decisiones de diseño, y proponer qué mejorar en el MCP de Frankencanvas.

---

## 0. Resumen

- **Mismo brief, misma guía** (`design-work/designv2.md`, sistema v5): una pantalla *Customers* de un CRM de tienda
  online tipo Shopify, 1440×1024.
- **Frankencanvas:** ~340 llamadas, ~190 elementos sueltos, cálculo de coordenadas a mano y un script de Python para
  alinear textos. El resultado no quedó dentro del Frame y **no se pudo verificar visualmente** (no hay render).
- **Pencil:** 12 llamadas `execute` (~19 en total). Tokens, auto layout, iconos y Geist. Lo verifiqué con exportaciones
  PNG, y eso permitió corregir tres problemas reales antes de entregar.
- **La diferencia está sobre todo en la API del MCP, no en el lienzo.** Frankencanvas ya tiene Frames y tableros
  "Design" en la app, pero el MCP no los expone. Tampoco expone layout, lotes, tipografía, iconos, tokens ni render.
- **Lo que más rendiría, en orden:** (1) Frame + parentesco, (2) auto layout + texto con ancho fijo, (3) render a PNG,
  (4) creación por lotes con estilo incluido, (5) tipografía y colores por token.
- Parte del "demasiado" del diseño de Pencil **no es de la herramienta**: fueron decisiones mías al tener más
  capacidad (ver §5).

---

## 1. Qué se hizo

| # | Herramienta | Tarea | Resultado |
|:-:|:--|:--|:--|
| 1 | Frankencanvas | Landing de restaurante en el tablero *Ejemplo1* | Rectángulos + textos. Los párrafos se salían (una sola línea de más de 1000 px). |
| 2 | Frankencanvas | "Hazlo dentro de un frame" | Imposible desde el MCP: primero un rectángulo que fingía ser frame; luego el usuario creó un Frame real y se alineó encima, **sin poder meter nada dentro**. |
| 3 | Frankencanvas | CRM *Customers* en el design *saas ejemplo*, siguiendo designv2 | 59 rectángulos + 130 textos colocados sobre el Frame "Desktop", **fuera de él**. Sin verificación visual. |
| 4 | Pencil | La misma pantalla, la misma guía | Un frame raíz con auto layout, tokens `v5-*` claro/oscuro, Lucide, Geist. Verificado con PNG y corregido. |

---

## 2. Cifras

| | Frankencanvas (tarea 3) | Pencil (tarea 4) |
|:--|:--|:--|
| Llamadas a herramientas | **~340** (63 `item_create` de formas, 4 fallidas · 59 `item_style` · 130 `item_create` de texto · 78 `item_style` de texto · ~10 de lectura, movimiento y vista) | **~19** (12 `execute`, 3 `read_skill`, 1 `get_app_state`, 2 lecturas de PNG, 1 `save`) |
| Elementos creados | ~190 sueltos, todos con `parent: null` | Árbol de frames con nombres (sidebar, topbar, content, strip, table, rows…) |
| Coordenadas calculadas a mano | Todas (centro del elemento, con offset −720/−512 del frame) | Ninguna (layout) |
| Ajustes de alineación | Crear → `board_read` (83 565 caracteres, desbordó el límite) → script de Python → `items_move` con 98 movimientos | Automáticos con `fill_container` / `justifyContent` |
| Verificación | Ninguna visual posible | 2 capturas + 3 PNG exportados; `ctx.problems` detectó recortes |
| Defectos detectados antes de entregar | 0 (no había cómo verlos) | 3 (etiqueta de estado cortada, email cortado, tabla desplazada +50 px) |
| ¿Dentro del Frame? | No | Sí (es el frame raíz) |

---

## 3. Hallazgos en el MCP de Frankencanvas

Cada hallazgo incluye lo que pasó en la sesión, el impacto y la propuesta.

### F1 · El MCP no tiene Frame, aunque la app sí

- **Evidencia:** `item_create` con `{"Frame": {...}}` devolvió
  `unknown variant 'Frame', expected one of 'Note', 'Scene', 'Text', 'Rect', 'Ellipse', ...`.
  Sin embargo, `board_read` sí devuelve `{"kind": {"Frame": {"clips_content": true}}}` en los frames que creó el
  usuario, y los tableros tienen `kind: "Design"`.
- **Impacto:** la app y el MCP están desalineados. El agente tuvo que fingir el frame con un `Rect`, y el usuario tuvo
  que crear los frames a mano.
- **Propuesta:** añadir `Frame` a `ItemKind` (`clips_content`, `radius`, más fill y stroke desde el estilo).

### F2 · No se puede meter nada dentro de otro elemento

- **Evidencia:** `wall_insert` sobre el Frame → `item 34 is not a wall`. Mover un elemento encima del Frame con
  `items_move` deja `parent: null`. `item_create` solo tiene el parámetro `wall`.
- **Impacto:** el diseño no se puede mover, recortar ni exportar como unidad. "Hazlo dentro de un frame" no tiene
  solución vía MCP.
- **Propuesta:** parámetro `parent` en `item_create` y una herramienta `items_reparent(board, items, parent, index?)`,
  con posiciones relativas al padre.

### F3 · No hay motor de layout: todo es absoluto y por centro

- **Evidencia:** para cada uno de los ~190 elementos hubo que pasar de coordenadas de diseño (esquina superior
  izquierda) a coordenadas del mundo (centro): `x = X + w/2 − 720`, `y = Y + h/2 − 512`. Para alinear textos a la
  izquierda hace falta su ancho, y ese ancho solo se conoce **después** de crearlos. Eso obliga a crear, leer el
  tablero, calcular en Python y mover.
- **Impacto:** es el mayor coste de la sesión. También explica por qué los números quedaron alineados a la izquierda
  (alinearlos a la derecha costaba otra vuelta) y por qué los espaciados no son tan regulares.
- **Propuesta:** auto layout en `Frame`, como en Pencil o Figma: `layout` (horizontal/vertical/none), `gap`, `padding`,
  `align`, `justify`, y tamaños `fit` / `fill` / número.
  Como paso mínimo: un `anchor` (`center` | `top_left`) en posiciones y `text_align` en textos.

### F4 · El texto no tiene ancho fijo ni ajuste de línea

- **Evidencia:** en la landing se creó un párrafo con `size: {x: 620, y: 70}` y volvió como `1013.8 × 29`: el tamaño se
  ignora y el texto va en una sola línea. Hubo que meter `\n` a mano en cada párrafo y en cada descripción de tarjeta.
- **Propuesta:** `text_growth: "auto" | "fixed_width" | "fixed_size"` y respetar `size.x` cuando corresponda.

### F5 · No hay lotes, y el estilo no se puede pasar al crear

- **Evidencia:** cada elemento cuesta 2 llamadas (`item_create` + `item_style`). Unos 190 elementos dieron unas 330
  llamadas. La única operación en lote de la sesión, `items_move` con 98 movimientos, demostró que el lote funciona.
- **Impacto:** lentitud, mucho ruido en el chat y más superficie para errores.
- **Propuesta, de menor a mayor alcance:**
  1. `style` dentro de `item_create`.
  2. `items_create(board, items[])`.
  3. Una herramienta `execute` con JS (bucles, helpers, ids devueltos por nombre), como la de Pencil. Es la que más
     multiplica: la barra lateral entera, con 10 entradas de menú, 2 grupos y el bloque del usuario, se hizo en **una** llamada en
     Pencil.

### F6 · No hay tokens: los colores van como RGBA crudos

- **Evidencia:** `item_style` solo acepta `Rgba` (`[87, 83, 78, 255]`, repetido decenas de veces). El proyecto sí tiene
  colores (Ink, Wax, Rust, Moss) y el esquema ya tiene `ColorRef` (`palette` | `project` | `custom`), pero solo en
  kanban y tablas.
- **Impacto:** la guía v5 define tokens claro/oscuro. En Frankencanvas no se pueden expresar, así que cambiar de tema
  o ajustar un color significa tocar cada elemento.
- **Propuesta:** aceptar `ColorRef` en `item_style`, y variables de proyecto (color, número, texto) con temas.

### F7 · No hay control tipográfico en los textos

- **Evidencia:** `Text` solo tiene `font_size`; el peso solo se logra con `**negrita**` en el markdown, y no hay
  familia. En la captura del usuario casi todo se ve en seminegrita, así que ubicación, pedidos y gasto pesan igual
  que el nombre del cliente. La guía pide Geist. Existen `font_import` y `project_font_create`, pero no se pueden
  aplicar a un `Text`.
- **Propuesta:** `font_family` (o una referencia a fuente del proyecto), `font_weight`, `letter_spacing` y
  `line_height` en `Text`.

### F8 · No hay iconos

- **Impacto:** menú, botones y estados sin iconos. La guía pide Lucide y que un estado nunca dependa solo del color.
- **Propuesta:** un tipo `Icon` con `library` (lucide…), `name`, `size` y `color`.

### F9 · No se puede ver lo que se hizo

- **Evidencia:** ninguna herramienta renderiza un tablero o una región a imagen; `page_export` y `file_export` son para
  páginas y archivos. Las dos entregas de Frankencanvas se hicieron a ciegas (lo dije en el chat en ambas).
  En Pencil, el PNG mostró una etiqueta "Abandoned checkout · $142.50" cortada y la tabla desplazada, y ambas se
  corrigieron.
- **Propuesta:** `board_render(board, item? | region?, scale?) → png` devuelto como imagen.

### F10 · No se detectan problemas de layout

- **Evidencia:** en Pencil, `Get(..., (n, c) => c.problems)` dio `Status pill | partially clipped` y
  `Email | partially clipped`, sin necesidad de mirar la imagen.
- **Propuesta:** `board_check(board, item?)` que devuelva solapes, elementos fuera de su frame y texto que se desborda.

### F11 · `board_read` no escala

- **Evidencia:** con ~190 elementos devolvió 83 565 caracteres, superó el límite de la herramienta y se guardó en un
  archivo que hubo que procesar con Python. Cada elemento trae sellos de creación y edición, estilo completo y
  transformación.
- **Propuesta:** parámetros `ids`, `kinds`, `within` (caja), `fields` y `compact: true` (id, tipo, nombre, posición y
  tamaño).

### F12 · `Ellipse` falla al llegar desde un cliente JSON

- **Evidencia:** `kind: "Ellipse"` → `unknown variant '"Ellipse"'`: la cadena llegó con comillas. Se usó
  `Rect` con `radius = tamaño/2`.
- **Propuesta:** aceptar también `{"Ellipse": {}}`, o hacer que todos los tipos sean objetos.

### F13 · Valores por defecto inesperados

- **Evidencia:** cada `Rect` nace con `stroke: [24,20,32,255]` y `text_color: [24,20,32,255]`. En casi todos hubo que
  poner `stroke_width: 0` explícitamente.
- **Propuesta:** por defecto, sin borde, o documentarlo en el esquema.

### F14 · `arrange_align` solo alinea a la caja del grupo

- **Evidencia:** para alinear textos al borde de su tarjeta hubo que incluir la tarjeta en el grupo, y no hay manera
  de decir "a la izquierda, con 18 px de margen".
- **Propuesta:** `align_to: item` con `inset`.

### F15 · Por verificar: tablero que desaparece

- `workspace_tree` listó "Six seven" (id 6, tipo Design). Minutos después, `board_read(6)` devolvió
  `board 6 does not exist`. Puede que el usuario lo borrara entre una llamada y otra. Si no fue así, el árbol devolvió
  datos obsoletos.

### Lo que sí funcionó bien en Frankencanvas

- **Modo en vivo:** `board_open`, `view_set {fit: true}` y `app_status`. El agente vio al instante la selección del
  usuario y el Frame que acababa de crear.
- **`history_checkpoint`:** cada petición se deshace en un solo paso.
- **`search` y `workspace_tree`:** claros y rápidos para encontrar "ejemplo1" y "saas ejemplo".
- **Errores útiles:** `unknown variant` lista las opciones válidas, y eso permitió confirmar F1 en una sola llamada.
- **`items_move` en lote, `items_reorder` y `arrange_align`.**
- **`items_synced_copy`** ya existe y podría ser la base de componentes e instancias (filas repetidas).

---

## 4. Pencil: qué hizo bien y dónde falló

**Bien**

- **`execute` con JS:** bucles y helpers (`nav()`, `btn()`, `cell()`). La barra lateral, la tira de resumen y la
  tabla de 9 filas salieron en 3 llamadas.
- **Auto layout y `fill_container`:** cero coordenadas. Las columnas de la tabla se definen una vez y las filas las
  siguen.
- **Variables con temas:** los tokens v5 de la guía se trasladaron 1:1 (`$v5-fg2`, `$v5-red-soft`…).
- **Iconos Lucide y fuentes de Google (Geist).**
- **Mapa nombre→id** devuelto en cada llamada, y nodos con nombres legibles.
- **`Get` con `bounds` y `problems`**, más `TakeScreenshot` y `Export`: verificación estructural y visual en el
  mismo flujo.

**Fallos (ya documentados en designv2 §2.2)**

- **Desplazamiento de +50 px** al insertar en un frame que ya existe. Se arregló copiando la pantalla en su sitio y
  borrando la original.
- **Icono inexistente:** `clock` no está en Lucide (el aviso llegó al momento; se usó `alarm-clock`).
- **Falsos "fully clipped"** antes de esa copia.
- **Capturas pequeñas** (~400 px). Para ver detalle hay que exportar a `scale: 1`.

---

## 5. Diferencias de diseño: herramienta vs decisión

| Diferencia visible | Causa | ¿De quién? |
|:--|:--|:--|
| Jerarquía tipográfica (400/500/600 vs todo seminegrita) | No hay peso ni familia en `Text` (F7) | Herramienta |
| Iconos en menú, botones y estados | No hay tipo `Icon` (F8) | Herramienta |
| Números alineados a la derecha, columnas consistentes | Sin layout, alinear a la derecha costaba otra ronda (F3) | Herramienta |
| Padding y gaps regulares | Layout vs coordenadas a mano (F3) | Herramienta |
| Correcciones tras ver el PNG (etiqueta y email cortados, fila de más) | Hay render y `problems` (F9, F10) | Herramienta |
| Colores consistentes por token | Variables vs RGBA (F6) | Herramienta |
| **"Demasiado":** "Store open", Ask y Alerts, "2 shops", contador de Disputes, chevrons en la tira, etiquetas con icono **e** importe, dos filtros, 6 de 9 filas en color | Con más capacidad, añadí más | **Decisión de diseño** |

**Lección:** que la herramienta deje hacer más no significa que la pantalla lo necesite. La versión sobria quitaría:
el importe y el icono de las etiquetas, los chevrons, "Store open" / Ask / Alerts, "2 shops", el contador de Disputes,
el botón en las filas "Active" y el filtro "Sort". Vale la pena una regla en designv2 §9.1 del estilo de
"una señal por fila".

---

## 6. Recomendaciones priorizadas para el MCP de Frankencanvas

**P0 — sin esto no se pueden diseñar pantallas**

1. **Frame + parentesco** (F1, F2): `Frame` en `ItemKind`, `parent` en `item_create`, `items_reparent`.
2. **Auto layout en Frame + texto con ancho fijo** (F3, F4).
3. **Render a PNG** (F9).

**P1 — coste y calidad**

4. **Lotes:** `style` en `item_create`, `items_create[]` o, mejor, una herramienta `execute` con script (F5).
5. **Tipografía en `Text`:** familia, peso, interletrado, interlineado (F7).
6. **`ColorRef` y variables con temas** en los estilos (F6).
7. **`board_read` compacto y filtrable** (F11).

**P2 — pulido**

8. **Tipo `Icon`** (F8).
9. **`board_check`** con problemas de layout (F10).
10. **`Ellipse` como objeto y valores por defecto sin borde** (F12, F13).
11. **`align_to` contenedor con `inset`** (F14).
12. **Componentes e instancias** sobre `items_synced_copy`.

### Esbozo de API (orientativo)

```jsonc
// item_create con padre, layout y estilo en una sola llamada
{
  "board": 18,
  "parent": 1,                                // Frame "Desktop"
  "kind": { "Frame": { "clips_content": false,
            "layout": "vertical", "gap": 20, "padding": [28, 32],
            "align": "start", "justify": "start" } },
  "size": { "x": "fill", "y": "fit" },
  "style": { "fill": { "type": "project", "color": 21 },   // token v5-surface
             "stroke": { "type": "project", "color": 23 }, "stroke_width": 1, "radius": 12 }
}

// texto con ancho que llena el padre y tipografía
{ "kind": { "Text": { "text": "Customers", "font_size": 24, "font_family": "Geist",
                      "font_weight": 600, "letter_spacing": -0.5,
                      "text_growth": "fixed_width" } },
  "size": { "x": "fill" } }

// render para verificar
{ "tool": "board_render", "board": 18, "item": 1, "scale": 1 }   // → imagen PNG
```

---

## 7. Prueba de aceptación sugerida

Repetir **este mismo brief** (designv2 → pantalla *Customers*, 1440×1024) después de los cambios P0/P1 y medir:

| Criterio | Meta |
|:--|:--|
| Llamadas a herramientas | ≤ 20 |
| Coordenadas calculadas a mano | 0 |
| Todo dentro del Frame (padre correcto) | Sí |
| Geist con 3 pesos, iconos Lucide, tokens v5 | Sí |
| Verificado con render antes de entregar | Sí |
| Diferencia visual con el PNG de Pencil | Mínima, al compararlos lado a lado |

---

## Anexo A · Errores literales de la sesión

```text
item_create {"Frame": {...}}       → unknown variant `Frame`, expected one of `Note`, `Scene`, `Text`, `Rect`,
                                     `Ellipse`, `Path`, `Media`, `Wall`, `BoardRef`, `BoardShortcut`, `Page`, ...
wall_insert(wall = Frame 34)       → item 34 is not a wall
item_create kind "Ellipse"         → unknown variant `"Ellipse"`, expected one of `Note`, ... `Ellipse` ...
board_read(6)                      → board 6 does not exist   (aparecía en workspace_tree)
board_read(18) con ~190 elementos  → result (83,565 characters) exceeds maximum allowed tokens
```

Pencil (para comparar):

```text
Icon 'clock' was not found in the 'lucide' icon set.
Collapsed size: node uses 'fit_content' ... has no children to size from
Status pill | Col · Status | partially clipped
```

## Anexo B · Cronología resumida

1. Descubrimiento: `workspace_tree`, `app_status` y `search` encontraron "Ejemplo1" y "saas ejemplo".
2. Landing en *Ejemplo1*: rectángulos y textos; los párrafos y las tarjetas se desbordaban.
3. "Hazlo dentro de un frame": se comprobó que el MCP no tiene `Frame` ni parentesco. Se adoptó el Frame del usuario,
   se redimensionó y se alineó todo encima, fuera de él.
4. CRM en *saas ejemplo* (Frankencanvas): ~340 llamadas y un script de alineación, sin verificación visual.
5. El mismo CRM en Pencil: tokens y barra lateral → topbar y tira → tabla → arreglos → copia en su sitio → PNG →
   ajustes de columnas → PNG final → guardado.
6. Comparación del usuario: "el de Pencil se ve mucho mejor, pero es demasiado". Origen de §5.
