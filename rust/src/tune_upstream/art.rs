//! Pixel-art sheets from Folia dee99ca4. Non-ink pixels stay transparent.
pub const GUITAR: &[&str] = &[
    "..................hh",
    "...............nnnh.",
    "..bbb.......nnn.....",
    ".bbbbbb..nnn........",
    "bbpkpbbnn...........",
    "bbbppbbb............",
    ".bbbbbb.............",
];
pub const BOOK: &[&str] = &[
    "bbbbb.bbbbb",
    "bcccckccccb",
    "bckkcbckkcb",
    "bcccckccccb",
    "bbbbbbbbbbb",
];
pub const PAGE: &[&str] = &["....c", "...cc", "..ccc"];
pub const CUP: &[&str] = &["ccc.", "cccc", "ccc."];
pub const PLANE: &[&str] = &["w....", "www..", "wwwww"];
pub const STONE: &[&str] = &["ss", "ss"];
pub const SPROUT: &[&[&str]] = &[
    &["g...g", ".g.g.", "..g..", "..g.."],
    &[".g..g", "..gg.", "..g..", "..g.."],
];
pub const UMBRELLA: &[&str] = &[
    ".......rrrrrrr.......",
    "....rrrrrrrrrrrrr....",
    ".rrrrrrrrrrrrrrrrrrr.",
    "rrrrrrrrrrrrrrrrrrrrr",
    "k....k....k....k....k",
];
pub const FLOWER: &[&str] = &[".p.", "pyp", ".p.", ".g.", ".g."];
pub const CAT: &[&[&str]] = &[
    &[
        ".o...o....",
        ".ooooo...o",
        ".okook..o.",
        ".ooooooo..",
        "..oooooo..",
        "..o.o.o.o.",
    ],
    &[
        ".o...o....",
        ".ooooo....",
        ".okook...o",
        ".oooooooo.",
        "..oooooo..",
        "..o.o.o.o.",
    ],
];
pub const SHADES: &[&str] = &["kkkkkkkkkkk", ".kkk...kkk."];
pub const BIRD: &[&[&str]] = &[
    &["..uu..", ".uuku.", "uuuuuy", "..y.y."],
    &["......", "..uu..", ".uukuy", "uuuuu."],
];
pub const FISH: &[&[&str]] = &[
    &["..u....u", ".uuuu.uu", "ukuuuuu.", ".uuuu.uu"],
    &["..u.....", ".uuuu..u", "ukuuuuuu", ".uuuu..u"],
];
pub const MUSIC: &[&str] = &[
    "..#######",
    "..#######",
    "..#.....#",
    "..#.....#",
    "..#.....#",
    "..#...###",
    "###...###",
    "###......",
];
pub const NOTE: &[&str] = &["..##.", "..#.#", "..#..", "..#..", "###..", "###.."];
pub const CRESCENT: &[&str] = &[
    "...####..",
    "..###....",
    ".###.....",
    "###......",
    "###......",
    "###.....#",
    ".###...##",
    "..######.",
    "...####..",
];
pub const PRISM: &[&str] = &["...#...", "..#.#..", ".#...#.", "#######"];
pub const BELL: &[&str] = &[
    "....#....",
    "...###...",
    "..#...#..",
    ".#.....#.",
    ".#.....#.",
    ".#.....#.",
    "#.......#",
    "#########",
    "...###...",
];
pub const SLEEP: &[&str] = &["#####", "...#.", "..#..", ".#...", "#####"];
pub const CRYSTAL: &[&str] = &["..#..", ".#.#.", "#...#", "#.#.#", ".#.#.", "..#.."];
pub const KNOT: &[&str] = &[
    "....###....",
    "...#...#...",
    "..####..##.",
    ".#....##..#",
    "#..##..#..#",
    "#.#..#..##.",
    ".##..#..#.#",
    "#..#..##..#",
    "#..##....#.",
    ".##..####..",
    "...#...#...",
    "....###....",
];
pub const ICON_FLOWER: &[&str] = &[
    "....#....",
    ".#..#..#.",
    "..#...#..",
    "....#....",
    "##.###.##",
    "....#....",
    "..#...#..",
    ".#..#..#.",
    "....#....",
];
pub const ICON_BOOK: &[&str] = &[
    ".###...###.",
    "#...#.#...#",
    "#....#....#",
    "#.##.#.##.#",
    "#....#....#",
    "#.##.#.##.#",
    "#....#....#",
    ".####.####.",
    ".....#.....",
];
pub const WHALE: &[&str] = &[
    "...#.#........",
    "..#.#.#.......",
    "....#.........",
    "...#####...#.#",
    ".########..###",
    "###.######..#.",
    "###########.#.",
    ".##.....####..",
    "..#####.......",
];
pub const BUBBLE: &[&str] = &[".##.", "#..#", "#..#", ".##."];
pub const STAR: &[&str] = &[
    "....#....",
    "....#....",
    "...###...",
    "..#####..",
    "#########",
    "..#####..",
    "...###...",
    "....#....",
    "....#....",
];
pub const PAIR: &[&str] = &[
    "..#......",
    ".###.....",
    "#####....",
    ".###..#..",
    "..#..###.",
    "......#..",
];
pub const HEAD: &[&str] = &[
    ".....hhhhhh.....",
    "...hhhhhhhhhh...",
    "..hhhhhhhhhhhh..",
    ".hhhhhhhhhhhhhh.",
    ".hhhhhhhhhhhhhh.",
    ".hhhhshhhhshhhh.",
    ".hhhssshhssshhh.",
    ".hhsssssssssshh.",
    ".hhsssssssssshh.",
    ".hhsssssssssshh.",
    ".hhhsssssssshhh.",
    ".hhhhsssssshhhh.",
];
pub const WINGS: &[&str] = &[
    ".....aa", "...aaaa", ".aaaaaa", "aaaaaa.", "aa..a..", "a......",
];
pub const FOLIA_LOCKS: &[&str] = &[
    "hhhhh", "hhhhh", "hhhhh", "hhhhh", ".hhhh", ".hhhh", "..hh.",
];
pub const SILVER_LOCKS: &[&str] = &[
    "..hhh", ".hhhh", ".hahh", "hhahh", "haah.", ".aa..", "..a..",
];
pub const DARK_LOCKS: &[&str] = &["hhhh", "hhhk", "hhhk", "hahk", "hahk", "ahh.", ".h.."];
pub const TAIL: &[&str] = &[
    ".....hh..",
    "...hhhhh.",
    "..hhhhhhh",
    "hhhhhhhww",
    ".hhhhwww.",
    "....www..",
    "....w....",
];
pub const LOCKS: &[&str] = &["..hhh", ".hhhh", "hhhhh", "hhhhh", "h.hh.", "..h.."];
pub const TO_MOUTH: &[&str] = &["ss..", "ss..", ".cc.", "..cc"];
pub const TO_EYE: &[&str] = &["ss..", "ss..", ".c..", ".cc.", "..c.", "..cc", "...c"];
pub const TO_HEAD: &[&str] = &[
    "ss.", "ss.", ".c.", ".c.", ".c.", ".c.", ".c.", ".c.", ".c.", ".c.", ".c.", ".c.", ".c.",
    "cc.",
];
pub const HELD: &[&str] = &["ss....ss", "ss....ss"];
pub const TOGETHER: &[&str] = &[".ssss.", "ssssss"];
pub const OUTWARD: &[&str] = &["cccss", "...ss"];
pub const DOWNWARD: &[&str] = &["cc...", ".cc..", "..ss.", "..ss."];
pub const CHATGPT: &[&str] = &[
    ".aaawwwaaa.",
    ".aawwwwwaa.",
    "...awwwa...",
    "..wwawaww..",
    "..wwwwwww..",
    ".wwwwwwwww.",
];
pub const CLAUDE: &[&str] = &[
    ".wwkkkkkww.",
    ".wwwkkkwww.",
    "..wkkwkkw..",
    "..kkwhwkk..",
    ".kkwwwwwkk.",
    ".kwwwwwwwk.",
];
pub const DEEPSEEK: &[&str] = &[
    ".kkwwkwwkk.",
    ".kkwkkkwkk.",
    "..kkwwwkk..",
    "..kwwwwwk..",
    ".kwwwwwwwk.",
    ".kkkkkkkkk.",
];
pub const FOLIA: &[&str] = &[
    ".wwaawaaww.",
    ".wwaaaaaww.",
    "...wawaw...",
    "..waawaaw..",
    "..wwwwwww..",
    ".wwwwwwwww.",
];
pub const KIMI: &[&str] = &[
    ".wwkkwkkww.",
    ".wwwkkkwww.",
    "...kwawk...",
    "..kkkwkkk..",
    ".kkkwwwkkk.",
    "kkkwwwwwkkk",
];
pub const GLM: &[&str] = &[
    ".wwkkwkkww.",
    ".wwwkkkwww.",
    "..kkkakkk..",
    "..kkkwkkk..",
    ".kkkwwwkkk.",
    ".kkwwwwwkk.",
];
pub const GEMINI: &[&str] = &[
    ".kkkwswkkk.",
    ".kkkwwwkkk.",
    "..kkkakkk..",
    "..kkahakk..",
    ".kkhhahhkk.",
    ".kwwwwwwwk.",
];
pub const WAVE0: &[&str] = &[
    "...ss.", "...ss.", "...ss.", "..cc..", "..cc..", ".cc...", "cc....", "c.....",
];
pub const WAVE1: &[&str] = &[
    ".....ss", ".....ss", "....ss.", "...cc..", "..cc...", ".cc....", "cc.....", "c......",
];
pub const POINT: &[&str] = &[
    ".......ss",
    "......ss.",
    ".....ss..",
    "....cc...",
    "...cc....",
    "..cc.....",
    ".cc......",
    "cc.......",
];
