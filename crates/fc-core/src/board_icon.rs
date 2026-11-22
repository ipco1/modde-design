//! Board icons (DR2.2.3, DR2.2.4): the icon library with the words each icon stands for, the automatic icon picked
//! from a board's name, and the suggestions the icon picker shows (by name, per word, initials, free search).
//!
//! The library holds icon *names* (Phosphor slugs such as "ghost"); the app draws them. A board whose icon is
//! [`CardIcon::Auto`] shows the best match for its current name, so renaming the board changes the icon until the
//! user picks one. The app has a test that every name here has an SVG.

use crate::assets::AssetId;
use crate::board_settings::CardIcon;
use crate::workspace::BoardKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One icon of the library and the words that suggest it. Words are lower case, without accents.
pub struct LibraryIcon {
    pub name: &'static str,
    pub words: &'static [&'static str],
}

/// Most suggestions the picker shows for one search or one word.
pub const MAX_SUGGESTIONS: usize = 12;
/// A word of the name matches a longer library word that starts with it (or the other way round) from this many
/// letters, so "character" finds "characters" and "photo" finds "photography".
const MIN_PREFIX_LETTERS: usize = 4;
/// Most initials an icon shows ("AII" for "Act II intro" would be three).
const MAX_INITIALS: usize = 2;
/// Longest number shown as an icon ("2024" fits, a phone number doesn't).
const MAX_NUMBER_DIGITS: usize = 4;
/// Longest number shown after the name's first letter ("S12").
const MAX_LETTER_NUMBER_DIGITS: usize = 2;

/// What a board card, crumb or tree row shows as the board's icon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ShownIcon {
    /// An icon of the library, by name.
    Library { name: String },
    /// Letters or digits drawn as the icon.
    Initials { text: String },
    /// An image from the project's assets.
    Image { asset: AssetId },
    /// The plain board or folder icon (nothing in the name matched).
    Kind { kind: BoardKind },
}

// ponytail: the word lists are the lead's judgment, English plus a few Spanish words because the owner names boards
// in Spanish. Grow them when a name the owner uses gets the plain icon.
pub const LIBRARY: &[LibraryIcon] = &[
    LibraryIcon { name: "ghost", words: &["ghost", "ghosts", "spooky", "halloween", "kiroween", "haunted", "spirit", "fantasma"] },
    LibraryIcon { name: "skull", words: &["skull", "death", "dead", "horror", "pirate", "muerte", "calavera"] },
    LibraryIcon { name: "bone", words: &["bone", "bones", "skeleton", "hueso"] },
    LibraryIcon { name: "moon", words: &["moon", "night", "luna", "noche"] },
    LibraryIcon { name: "moon-stars", words: &["dream", "dreams", "sleep", "sueno"] },
    LibraryIcon { name: "sun", words: &["sun", "summer", "day", "sol", "verano"] },
    LibraryIcon { name: "star", words: &["star", "favorite", "favourites", "best", "estrella"] },
    LibraryIcon { name: "sparkle", words: &["magic", "sparkle", "new", "wow", "magia"] },
    LibraryIcon { name: "magic-wand", words: &["wand", "wizard", "spell", "witch", "bruja"] },
    LibraryIcon { name: "heart", words: &["love", "heart", "wedding", "romance", "amor", "boda"] },
    LibraryIcon { name: "fire", words: &["fire", "hot", "trending", "fuego"] },
    LibraryIcon { name: "flame", words: &["flame", "candle", "vela", "llama"] },
    LibraryIcon { name: "tree", words: &["tree", "forest", "woods", "nature", "bosque", "arbol"] },
    LibraryIcon { name: "leaf", words: &["leaf", "autumn", "fall", "eco", "green", "otono", "hoja"] },
    LibraryIcon { name: "flower", words: &["flower", "flowers", "spring", "garden", "flor", "jardin", "primavera"] },
    LibraryIcon { name: "plant", words: &["plant", "plants", "grow", "growth", "planta"] },
    LibraryIcon { name: "cat", words: &["cat", "cats", "kitten", "gato"] },
    LibraryIcon { name: "dog", words: &["dog", "dogs", "puppy", "perro"] },
    LibraryIcon { name: "paw-print", words: &["pet", "pets", "animal", "animals", "mascota"] },
    LibraryIcon { name: "bird", words: &["bird", "birds", "pajaro"] },
    LibraryIcon { name: "fish", words: &["fish", "sea", "ocean", "pez", "mar"] },
    LibraryIcon { name: "bug", words: &["bug", "bugs", "insect", "issues", "error"] },
    LibraryIcon { name: "butterfly", words: &["butterfly", "mariposa"] },
    LibraryIcon { name: "horse", words: &["horse", "caballo"] },
    LibraryIcon { name: "car", words: &["car", "cars", "drive", "road", "coche", "carretera"] },
    LibraryIcon { name: "airplane", words: &["travel", "trip", "flight", "vacation", "holiday", "viaje", "vacaciones"] },
    LibraryIcon { name: "rocket", words: &["launch", "rocket", "startup", "space", "lanzamiento"] },
    LibraryIcon { name: "planet", words: &["planet", "planets", "universe", "galaxy", "planeta"] },
    LibraryIcon { name: "alien", words: &["alien", "aliens", "ufo", "scifi"] },
    LibraryIcon { name: "robot", words: &["robot", "robots", "ai", "bot", "agent", "agents"] },
    LibraryIcon { name: "train", words: &["train", "rail", "tren"] },
    LibraryIcon { name: "bicycle", words: &["bike", "bicycle", "cycling", "bici"] },
    LibraryIcon { name: "boat", words: &["boat", "ship", "sail", "barco"] },
    LibraryIcon { name: "anchor", words: &["anchor", "harbor", "port", "ancla"] },
    LibraryIcon { name: "map-trifold", words: &["map", "maps", "world", "mapa"] },
    LibraryIcon { name: "map-pin", words: &["location", "locations", "place", "places", "lugar", "lugares", "sitio"] },
    LibraryIcon { name: "globe", words: &["web", "website", "global", "internet", "mundo"] },
    LibraryIcon { name: "compass", words: &["explore", "direction", "discovery", "explorar"] },
    LibraryIcon { name: "mountains", words: &["mountain", "mountains", "landscape", "hike", "montana", "paisaje"] },
    LibraryIcon { name: "house", words: &["home", "house", "manor", "casa", "hogar", "mansion"] },
    LibraryIcon { name: "buildings", words: &["city", "architecture", "building", "office", "ciudad", "edificio"] },
    LibraryIcon { name: "castle-turret", words: &["castle", "kingdom", "fantasy", "castillo", "reino"] },
    LibraryIcon { name: "church", words: &["church", "chapel", "iglesia"] },
    LibraryIcon { name: "tent", words: &["camp", "camping", "festival", "acampada"] },
    LibraryIcon { name: "door", words: &["door", "entrance", "puerta", "entrada"] },
    LibraryIcon { name: "door-open", words: &["exit", "open", "salida"] },
    LibraryIcon { name: "stairs", words: &["stairs", "cellar", "basement", "escalera", "sotano"] },
    LibraryIcon { name: "bed", words: &["bedroom", "bed", "hotel", "dormitorio", "cama"] },
    LibraryIcon { name: "armchair", words: &["interior", "furniture", "living", "room", "rooms", "salon", "muebles"] },
    LibraryIcon { name: "lamp", words: &["lamp", "lighting", "lights", "lampara"] },
    LibraryIcon { name: "umbrella", words: &["beach", "rain", "playa", "lluvia"] },
    LibraryIcon { name: "coffee", words: &["coffee", "cafe", "morning", "break"] },
    LibraryIcon { name: "pizza", words: &["pizza", "snack"] },
    LibraryIcon { name: "hamburger", words: &["burger", "fastfood", "hamburguesa"] },
    LibraryIcon { name: "cooking-pot", words: &["cooking", "recipe", "recipes", "kitchen", "cocina", "receta", "recetas"] },
    LibraryIcon { name: "fork-knife", words: &["food", "restaurant", "dinner", "lunch", "comida", "cena"] },
    LibraryIcon { name: "wine", words: &["wine", "drinks", "bar", "vino"] },
    LibraryIcon { name: "beer-bottle", words: &["beer", "pub", "cerveza"] },
    LibraryIcon { name: "cake", words: &["birthday", "cake", "party", "cumpleanos", "fiesta", "tarta"] },
    LibraryIcon { name: "confetti", words: &["celebration", "event", "events", "celebracion", "evento"] },
    LibraryIcon { name: "balloon", words: &["balloon", "kids", "globo"] },
    LibraryIcon { name: "gift", words: &["gift", "gifts", "present", "christmas", "regalo", "navidad"] },
    LibraryIcon { name: "book", words: &["book", "novel", "chapter", "chapters", "libro", "novela", "capitulo"] },
    LibraryIcon { name: "book-open", words: &["story", "stories", "reading", "read", "lore", "historia", "lectura"] },
    LibraryIcon { name: "books", words: &["library", "books", "references", "reference", "biblioteca", "referencias"] },
    LibraryIcon { name: "scroll", words: &["script", "scripts", "screenplay", "legend", "guion"] },
    LibraryIcon { name: "notebook", words: &["notebook", "journal", "diary", "diario", "cuaderno"] },
    LibraryIcon { name: "note", words: &["notes", "note", "memo", "notas", "nota"] },
    LibraryIcon { name: "notepad", words: &["brief", "draft", "drafts", "outline", "borrador", "resumen"] },
    LibraryIcon { name: "quotes", words: &["quote", "quotes", "copy", "dialogue", "dialog", "cita", "dialogo"] },
    LibraryIcon { name: "text-aa", words: &["typography", "type", "font", "fonts", "lettering", "tipografia", "fuente"] },
    LibraryIcon { name: "pencil", words: &["writing", "write", "edit", "sketch", "sketches", "escritura", "boceto"] },
    LibraryIcon { name: "pen-nib", words: &["design", "illustration", "vector", "diseno", "ilustracion"] },
    LibraryIcon { name: "paint-brush", words: &["art", "paint", "painting", "artwork", "arte", "pintura"] },
    LibraryIcon { name: "palette", words: &["color", "colour", "colors", "colours", "palette", "colores", "paleta"] },
    LibraryIcon { name: "paint-bucket", words: &["fill", "texture", "textures", "textura"] },
    LibraryIcon { name: "image", words: &["image", "images", "photo", "photos", "picture", "imagen", "imagenes", "foto"] },
    LibraryIcon { name: "images", words: &["mood", "moodboard", "inspiration", "gallery", "visuals", "inspiracion", "galeria"] },
    LibraryIcon { name: "camera", words: &["camera", "photography", "shoot", "shots", "fotografia", "camara"] },
    LibraryIcon { name: "film-slate", words: &["film", "movie", "scene", "scenes", "shot", "pelicula", "escena", "escenas"] },
    LibraryIcon { name: "film-strip", words: &["animation", "storyboard", "frames", "animacion"] },
    LibraryIcon { name: "video-camera", words: &["video", "videos", "vlog", "recording", "grabacion"] },
    LibraryIcon { name: "monitor-play", words: &["trailer", "youtube", "stream", "streaming"] },
    LibraryIcon { name: "television", words: &["tv", "series", "show", "episode", "episodes", "serie", "episodio"] },
    LibraryIcon { name: "music-notes", words: &["music", "song", "songs", "soundtrack", "playlist", "musica", "cancion"] },
    LibraryIcon { name: "music-note", words: &["melody", "tune", "melodia"] },
    LibraryIcon { name: "microphone", words: &["podcast", "voice", "interview", "interviews", "voz", "entrevista"] },
    LibraryIcon { name: "headphones", words: &["audio", "listen", "sounds", "sound", "sonido"] },
    LibraryIcon { name: "speaker-high", words: &["sfx", "speaker", "loud", "ambience", "ambiente"] },
    LibraryIcon { name: "guitar", words: &["guitar", "band", "rock", "guitarra"] },
    LibraryIcon { name: "piano-keys", words: &["piano", "keys", "composition", "composicion"] },
    LibraryIcon { name: "game-controller", words: &["game", "games", "gaming", "play", "level", "levels", "juego", "juegos", "nivel"] },
    LibraryIcon { name: "puzzle-piece", words: &["puzzle", "puzzles", "mechanics", "plugin", "rompecabezas", "mecanicas"] },
    LibraryIcon { name: "dice-five", words: &["dice", "random", "tabletop", "boardgame", "dados"] },
    LibraryIcon { name: "sword", words: &["sword", "battle", "fight", "combat", "weapons", "espada", "batalla"] },
    LibraryIcon { name: "shield", words: &["security", "safety", "defense", "seguridad"] },
    LibraryIcon { name: "crown", words: &["king", "queen", "royal", "rey", "reina"] },
    LibraryIcon { name: "trophy", words: &["goals", "win", "award", "awards", "trofeo", "premio"] },
    LibraryIcon { name: "medal", words: &["achievement", "achievements", "logros"] },
    LibraryIcon { name: "flag", words: &["milestone", "milestones", "flag", "bandera", "hito"] },
    LibraryIcon { name: "target", words: &["target", "goal", "objective", "objectives", "focus", "objetivo", "objetivos"] },
    LibraryIcon { name: "lightbulb", words: &["idea", "ideas", "brainstorm", "concept", "concepts", "concepto"] },
    LibraryIcon { name: "brain", words: &["think", "thinking", "mind", "psychology", "mente"] },
    LibraryIcon { name: "flask", words: &["lab", "experiment", "experiments", "science", "laboratorio", "ciencia"] },
    LibraryIcon { name: "atom", words: &["physics", "atom", "fisica"] },
    LibraryIcon { name: "graduation-cap", words: &["school", "study", "course", "class", "university", "escuela", "estudio", "curso"] },
    LibraryIcon { name: "chalkboard", words: &["lesson", "lessons", "teaching", "workshop", "clase", "taller"] },
    LibraryIcon { name: "briefcase", words: &["work", "business", "job", "client", "clients", "trabajo", "negocio", "cliente"] },
    LibraryIcon { name: "money", words: &["money", "budget", "finance", "finances", "dinero", "presupuesto"] },
    LibraryIcon { name: "coins", words: &["costs", "price", "pricing", "coins", "precio", "costes"] },
    LibraryIcon { name: "wallet", words: &["expenses", "wallet", "gastos"] },
    LibraryIcon { name: "piggy-bank", words: &["savings", "save", "ahorro"] },
    LibraryIcon { name: "chart-bar", words: &["stats", "statistics", "metrics", "analytics", "estadisticas"] },
    LibraryIcon { name: "chart-line", words: &["growth", "sales", "trends", "ventas"] },
    LibraryIcon { name: "chart-pie", words: &["report", "reports", "data", "informe", "datos"] },
    LibraryIcon { name: "presentation-chart", words: &["pitch", "presentation", "deck", "slides", "presentacion"] },
    LibraryIcon { name: "calendar", words: &["calendar", "schedule", "plan", "planning", "agenda", "week", "calendario"] },
    LibraryIcon { name: "clock", words: &["time", "timeline", "history", "tiempo", "cronologia"] },
    LibraryIcon { name: "hourglass", words: &["deadline", "deadlines", "waiting", "plazo"] },
    LibraryIcon { name: "timer", words: &["timing", "sprint", "sprints", "pomodoro"] },
    LibraryIcon { name: "check-square", words: &["todo", "todos", "tasks", "task", "checklist", "tareas", "pendientes"] },
    LibraryIcon { name: "list-checks", words: &["list", "lists", "backlog", "requirements", "lista", "requisitos"] },
    LibraryIcon { name: "kanban", words: &["kanban", "pipeline", "workflow", "process", "proceso"] },
    LibraryIcon { name: "table", words: &["table", "spreadsheet", "inventory", "tabla", "inventario"] },
    LibraryIcon { name: "users", words: &["team", "people", "users", "characters", "cast", "equipo", "personajes", "gente"] },
    LibraryIcon { name: "users-three", words: &["community", "group", "audience", "comunidad", "grupo"] },
    LibraryIcon { name: "user", words: &["me", "profile", "personal", "character", "persona", "personaje", "perfil"] },
    LibraryIcon { name: "detective", words: &["mystery", "detective", "investigation", "clues", "misterio", "pistas"] },
    LibraryIcon { name: "mask-happy", words: &["theater", "theatre", "drama", "acting", "teatro"] },
    LibraryIcon { name: "chat-circle", words: &["chat", "feedback", "comments", "comentarios"] },
    LibraryIcon { name: "chats", words: &["meeting", "meetings", "discussion", "talks", "reunion", "reuniones"] },
    LibraryIcon { name: "envelope", words: &["email", "mail", "newsletter", "letter", "letters", "correo", "carta"] },
    LibraryIcon { name: "phone", words: &["phone", "call", "calls", "contact", "contacts", "telefono", "contacto"] },
    LibraryIcon { name: "megaphone", words: &["marketing", "campaign", "ads", "announcement", "campana", "publicidad"] },
    LibraryIcon { name: "share-network", words: &["social", "network", "share", "redes"] },
    LibraryIcon { name: "hash", words: &["tags", "hashtags", "channel", "etiquetas"] },
    LibraryIcon { name: "link", words: &["links", "bookmarks", "resources", "enlaces", "recursos"] },
    LibraryIcon { name: "code", words: &["code", "dev", "development", "programming", "software", "codigo", "programacion"] },
    LibraryIcon { name: "terminal", words: &["terminal", "cli", "shell", "backend", "server"] },
    LibraryIcon { name: "gear", words: &["settings", "config", "setup", "ajustes", "configuracion"] },
    LibraryIcon { name: "wrench", words: &["tools", "fix", "fixes", "maintenance", "herramientas"] },
    LibraryIcon { name: "hammer", words: &["build", "builds", "construction", "diy", "construccion"] },
    LibraryIcon { name: "toolbox", words: &["kit", "toolkit", "toolbox", "assets"] },
    LibraryIcon { name: "cube", words: &["3d", "model", "models", "product", "products", "modelo", "producto"] },
    LibraryIcon { name: "shapes", words: &["shapes", "branding", "brand", "identity", "logo", "logos", "marca", "identidad"] },
    LibraryIcon { name: "layout", words: &["layout", "wireframe", "wireframes", "ui", "ux", "interface", "maqueta"] },
    LibraryIcon { name: "browser", words: &["landing", "site", "page", "pages", "pagina"] },
    LibraryIcon { name: "device-mobile", words: &["mobile", "app", "apps", "ios", "android", "movil"] },
    LibraryIcon { name: "desktop", words: &["desktop", "computer", "screens", "screen", "pantalla", "pantallas"] },
    LibraryIcon { name: "cursor-click", words: &["prototype", "prototypes", "interaction", "click", "prototipo"] },
    LibraryIcon { name: "eye", words: &["vision", "review", "look", "watch", "revision"] },
    LibraryIcon { name: "eyeglasses", words: &["research", "glasses", "investigacion"] },
    LibraryIcon { name: "fingerprint", words: &["clue", "evidence", "crime", "crimen"] },
    LibraryIcon { name: "knife", words: &["murder", "slasher", "knife", "cuchillo"] },
    LibraryIcon { name: "key", words: &["key", "keys", "secret", "secrets", "access", "llave", "secreto"] },
    LibraryIcon { name: "lock", words: &["private", "locked", "privado"] },
    LibraryIcon { name: "archive", words: &["archive", "old", "backup", "archived", "archivo", "antiguo"] },
    LibraryIcon { name: "package", words: &["delivery", "shipping", "release", "releases", "envio", "entrega"] },
    LibraryIcon { name: "shopping-cart", words: &["shopping", "shop", "buy", "wishlist", "compras", "compra"] },
    LibraryIcon { name: "storefront", words: &["store", "ecommerce", "market", "tienda"] },
    LibraryIcon { name: "tag", words: &["label", "labels", "sale", "deals", "oferta"] },
    LibraryIcon { name: "t-shirt", words: &["clothes", "merch", "apparel", "ropa"] },
    LibraryIcon { name: "dress", words: &["fashion", "costume", "costumes", "outfit", "outfits", "moda", "vestuario", "disfraz"] },
    LibraryIcon { name: "baby", words: &["baby", "babies", "bebe"] },
    LibraryIcon { name: "heartbeat", words: &["health", "medical", "salud"] },
    LibraryIcon { name: "first-aid", words: &["hospital", "doctor", "emergency", "medico"] },
    LibraryIcon { name: "barbell", words: &["gym", "fitness", "workout", "training", "gimnasio", "entrenamiento"] },
    LibraryIcon { name: "person-simple-run", words: &["run", "running", "sport", "sports", "deporte", "correr"] },
    LibraryIcon { name: "soccer-ball", words: &["football", "soccer", "futbol"] },
    LibraryIcon { name: "snowflake", words: &["winter", "snow", "cold", "invierno", "nieve"] },
    LibraryIcon { name: "cloud", words: &["cloud", "weather", "sky", "nube", "cielo"] },
    LibraryIcon { name: "lightning", words: &["storm", "energy", "power", "electric", "tormenta", "rayo"] },
    LibraryIcon { name: "rainbow", words: &["rainbow", "pride", "arcoiris"] },
    LibraryIcon { name: "drop", words: &["water", "liquid", "blood", "agua", "sangre"] },
    LibraryIcon { name: "spiral", words: &["hypnosis", "spiral", "chaos", "espiral"] },
    LibraryIcon { name: "hand-heart", words: &["charity", "care", "volunteer", "ayuda"] },
    LibraryIcon { name: "handshake", words: &["partners", "partner", "deal", "agreement", "socios", "acuerdo"] },
];

/// What the icon picker offers for a board name and a search (`board_icon_suggest`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IconChoices {
    /// Library icons that match the whole name, best first. The first one is the automatic icon.
    pub suggested: Vec<String>,
    /// For each word of the name that matches something, the icons for that word alone.
    pub per_word: Vec<WordIcons>,
    /// Letters and numbers from the name, usable as `{"type": "initials", "text": ...}`.
    pub initials: Vec<String>,
    /// Library icons that match the search (empty without one).
    pub search_results: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WordIcons {
    pub word: String,
    pub icons: Vec<String>,
}

impl IconChoices {
    pub fn of(name: &str, query: &str) -> IconChoices {
        let owned = |names: Vec<&'static str>| names.into_iter().map(str::to_owned).collect();
        IconChoices {
            suggested: owned(suggest(name)),
            per_word: per_word(name).into_iter().map(|(word, icons)| WordIcons { word, icons: owned(icons) }).collect(),
            initials: initials(name),
            search_results: owned(search(query)),
        }
    }
}

/// The icon to show for a board with this icon setting, name and kind.
pub fn resolve(icon: &CardIcon, name: &str, kind: BoardKind) -> ShownIcon {
    match icon {
        CardIcon::Library { name } => ShownIcon::Library { name: name.clone() },
        CardIcon::Initials { text } => ShownIcon::Initials { text: text.clone() },
        CardIcon::Image { asset } => ShownIcon::Image { asset: asset.clone() },
        CardIcon::Auto => match suggest(name).first() {
            Some(found) => ShownIcon::Library { name: (*found).to_owned() },
            None => ShownIcon::Kind { kind },
        },
    }
}

/// Library icons that match the name, best first: icons matching more words of the name come first, then exact
/// matches before prefix matches, then library order.
pub fn suggest(name: &str) -> Vec<&'static str> {
    let words = words(name);
    let mut scored: Vec<(usize, &'static str)> = Vec::new();
    for (order, icon) in LIBRARY.iter().enumerate() {
        let score: u32 = words.iter().map(|word| match_score(word, icon.words)).sum();
        if score > 0 && !scored.iter().any(|(_, name)| *name == icon.name) {
            // Higher score first; the library order breaks ties.
            scored.push((usize::MAX - (score as usize) * LIBRARY.len() + order, icon.name));
        }
    }
    scored.sort_by_key(|(rank, _)| *rank);
    scored.into_iter().map(|(_, name)| name).take(MAX_SUGGESTIONS).collect()
}

/// For each word of the name (in order, without repeats), the library icons that match it alone.
pub fn per_word(name: &str) -> Vec<(String, Vec<&'static str>)> {
    let mut out: Vec<(String, Vec<&'static str>)> = Vec::new();
    for word in words(name) {
        if out.iter().any(|(seen, _)| *seen == word) {
            continue;
        }
        let icons = search(&word);
        if !icons.is_empty() {
            out.push((word, icons));
        }
    }
    out
}

/// Free search: icons whose name or words contain the query (all its words), library order.
pub fn search(query: &str) -> Vec<&'static str> {
    let terms = words(query);
    if terms.is_empty() {
        return Vec::new();
    }
    let matches = |icon: &LibraryIcon| {
        terms.iter().all(|term| icon.name.contains(term.as_str()) || match_score(term, icon.words) > 0)
    };
    let mut out: Vec<&'static str> = Vec::new();
    for icon in LIBRARY.iter().filter(|icon| matches(icon)) {
        if !out.contains(&icon.name) {
            out.push(icon.name);
        }
    }
    out.truncate(MAX_SUGGESTIONS);
    out
}

/// Text icons made from the name: its initials ("Act Two" → "AT"), and each number in it ("Scene 12" → "12").
pub fn initials(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let letters: String = name
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(|word| word.chars().next())
        .filter(|c| c.is_alphabetic())
        .take(MAX_INITIALS)
        .flat_map(char::to_uppercase)
        .collect();
    if !letters.is_empty() {
        out.push(letters);
    }
    let first_letter: Option<String> = name.chars().find(|c| c.is_alphabetic()).map(|c| c.to_uppercase().collect());
    let numbers = name.split(|c: char| !c.is_ascii_digit()).filter(|part| !part.is_empty());
    for number in numbers.filter(|number| number.len() <= MAX_NUMBER_DIGITS) {
        if let Some(letter) = &first_letter
            && number.len() <= MAX_LETTER_NUMBER_DIGITS
        {
            push_new(&mut out, format!("{letter}{number}"));
        }
        push_new(&mut out, number.to_owned());
    }
    out
}

fn push_new(out: &mut Vec<String>, text: String) {
    if !out.contains(&text) {
        out.push(text);
    }
}

/// Lower-case words of `text` without accents, split on anything that isn't a letter or digit.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| word.chars().flat_map(char::to_lowercase).map(fold_accent).collect())
        .collect()
}

/// `á` → `a` and the like, for the Latin letters names commonly use.
fn fold_accent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    }
}

/// 3 when `word` is one of `library_words`, 1 when one starts with the other (from `MIN_PREFIX_LETTERS`), else 0.
fn match_score(word: &str, library_words: &[&str]) -> u32 {
    let mut best = 0;
    for library_word in library_words {
        if word == *library_word {
            return 3;
        }
        let shorter = word.len().min(library_word.len());
        let is_prefix = library_word.starts_with(word) || word.starts_with(library_word);
        if shorter >= MIN_PREFIX_LETTERS && is_prefix {
            best = 1;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_automatic_icon_follows_the_words_of_the_name() {
        assert_eq!(resolve(&CardIcon::Auto, "Haunted manor", BoardKind::Board), ShownIcon::Library { name: "ghost".into() });
        assert_eq!(suggest("Characters")[0], "users");
        assert_eq!(suggest("Personajes")[0], "users", "Spanish names match too");
        assert_eq!(suggest("Música")[0], "music-notes", "accents are ignored");
        assert_eq!(suggest("Photography refs")[0], "camera");
    }

    #[test]
    fn a_name_with_no_known_word_shows_the_kind_icon() {
        let shown = resolve(&CardIcon::Auto, "Zzyzx", BoardKind::Folder);
        assert_eq!(shown, ShownIcon::Kind { kind: BoardKind::Folder });
    }

    #[test]
    fn a_chosen_icon_wins_over_the_name() {
        let chosen = CardIcon::Library { name: "skull".into() };
        assert_eq!(resolve(&chosen, "Music", BoardKind::Board), ShownIcon::Library { name: "skull".into() });
    }

    #[test]
    fn the_icon_matching_more_words_comes_first() {
        // "story" → book-open; "film scenes" both match film-slate.
        assert_eq!(suggest("Story film scenes")[0], "film-slate");
    }

    #[test]
    fn per_word_lists_each_word_that_matches_once() {
        let rows = per_word("Ghost ghost music zzz");
        let words: Vec<&str> = rows.iter().map(|(word, _)| word.as_str()).collect();
        assert_eq!(words, vec!["ghost", "music"]);
        assert!(rows[1].1.contains(&"music-notes"));
    }

    #[test]
    fn free_search_matches_icon_names_and_words() {
        assert!(search("cat").contains(&"cat"));
        assert!(search("recipes").contains(&"cooking-pot"));
        assert!(search("").is_empty());
        assert!(search("zzzz").is_empty());
    }

    #[test]
    fn initials_come_from_the_words_and_the_numbers() {
        assert_eq!(initials("Act two"), vec!["AT".to_owned()]);
        assert_eq!(initials("Scene 12"), vec!["S".to_owned(), "S12".to_owned(), "12".to_owned()]);
        assert_eq!(initials("2024"), vec!["2024".to_owned()]);
        assert!(initials("Call 5551234567").iter().all(|text| text.len() <= 2), "long numbers are left out");
        assert!(initials("  ").is_empty());
    }

    #[test]
    fn the_picker_choices_list_every_source() {
        let choices = IconChoices::of("Haunted cellar 2", "cat");
        assert_eq!(choices.suggested.first().map(String::as_str), Some("ghost"));
        assert!(choices.per_word.iter().any(|row| row.word == "cellar" && row.icons.contains(&"stairs".to_owned())));
        assert!(choices.initials.contains(&"HC".to_owned()));
        assert!(choices.search_results.contains(&"cat".to_owned()));
        assert!(IconChoices::of("Haunted", "").search_results.is_empty());
    }

    #[test]
    fn library_names_are_unique_and_words_are_lower_case_without_accents() {
        let mut names: Vec<&str> = LIBRARY.iter().map(|icon| icon.name).collect();
        names.sort();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "every icon is listed once");
        for icon in LIBRARY {
            for word in icon.words {
                assert_eq!(words(word), vec![(*word).to_owned()], "{}: {word}", icon.name);
            }
        }
    }
}
