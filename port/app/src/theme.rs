//! Was das Startfenster dieses Ports ausmacht. Bild und Schriften liegen in `app/start`.

pub const NAME: &str = "Fragile Dreams";
pub const TITLE: &[&str] = &["Fragile", "Dreams"];
pub const TITLE_TOP: f32 = 34.0;
pub const TITLE_STEP: f32 = 80.0;
pub const TITLE_SIZE: f32 = 104.0;
/// Die Überschrift der Einstellungen und der Steuerung.
pub const HEAD_SIZE: f32 = 60.0;
pub const TITLE_FACE: &str = "Start Titel";
pub const TITLE_FONT: &[u8] = include_bytes!("../start/titel.ttf");
pub const PICTURE: &[u8] = include_bytes!("../start/hintergrund.jpg");
pub const ACCENT: u32 = 0xffb0_4a68;
/// Liegt unter den Einstellungen und der Steuerung über dem Bild.
pub const DARK: u32 = 0xd81a_2844;
/// So viel Platz braucht die Einrichtung.
pub const GIGABYTES: u32 = 7;

/// Wozu, Tastatur und Maus, Gamepad: je deutsch und englisch.
pub const CONTROLS: &[[&str; 6]] = &[
    ["Gehen", "Walk", "W, A, S, D", "W, A, S, D", "linker Stick", "left stick"],
    ["Lampe und Zeiger", "Lamp and pointer", "Maus", "mouse", "rechter Stick, wenig", "right stick, pushed lightly"],
    ["Kamera drehen", "Turn the camera", "Maus am Bildrand", "mouse at the picture's edge", "rechter Stick, ganz", "right stick, pushed fully"],
    ["Angreifen, reden, wählen (A)", "Attack, talk, choose (A)", "linke Maustaste, Leertaste", "left button, Space", "A, RB", "A, RB"],
    ["Durch Setos Augen (B halten)", "Through Seto's eyes (hold B)", "rechte Maustaste, Rücktaste", "right button, Backspace", "RT, B", "RT, B"],
    ["Kamera hinter Seto (Z)", "Camera behind Seto (Z)", "Q, mittlere Maustaste", "Q, middle button", "LT, rechten Stick drücken", "LT, right stick pressed"],
    ["Zeiger zur Mitte", "Pointer to the middle", "", "", "linken Stick drücken", "left stick pressed"],
    ["Ducken (C)", "Crouch (C)", "C, linke Strg-Taste", "C, left Ctrl", "LB, X", "LB, X"],
    ["Tasche, Karte, Waffen, Ich", "Bag, map, weapons, about me", "Tab, M, F, I, Pfeiltasten", "Tab, M, F, I, arrow keys", "Steuerkreuz", "D-pad"],
    ["Fernbedienung ans Ohr", "Remote to the ear", "E", "E", "Y", "Y"],
    ["Plus (+)", "Plus (+)", "Escape, Enter", "Escape, Enter", "Menü", "Menu"],
    ["Minus (−)", "Minus (−)", "N", "N", "Ansicht", "View"],
    ["Menü des Ports", "The port's menu", "F2", "F2", "beide Sticks 1 s drücken", "both sticks held for 1 s"],
];
