//! Source-ordered tables from Folia dee99ca4 pet.ts. The order determines weighted draws.
use super::pet::{Need, Spec};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trick {
    Stretch,
    Yawn,
    SwingLegs,
    LookAround,
    Scratch,
    RubEyes,
    Doze,
    Read,
    Drink,
    Hum,
    Bubbles,
    Yoyo,
    Juggle,
    PaperPlane,
    Butterfly,
    KickStone,
    Tinker,
    Spin,
    Umbrella,
    Stargaze,
    SmellFlower,
    PetCat,
    CatchSnow,
    MoonGaze,
    Kite,
    HeartHands,
    Sunglasses,
    BirdOnHead,
    Fireflies,
    Fish,
    WaveBye,
}
use Trick::*;
pub const LIST: [Trick; 31] = [
    Stretch,
    Yawn,
    SwingLegs,
    LookAround,
    Scratch,
    RubEyes,
    Doze,
    Read,
    Drink,
    Hum,
    Bubbles,
    Yoyo,
    Juggle,
    PaperPlane,
    Butterfly,
    KickStone,
    Tinker,
    Spin,
    Umbrella,
    Stargaze,
    SmellFlower,
    PetCat,
    CatchSnow,
    MoonGaze,
    Kite,
    HeartHands,
    Sunglasses,
    BirdOnHead,
    Fireflies,
    Fish,
    WaveBye,
];
pub const SPECS: [Spec; 31] = [
    Spec {
        need: Need::Feet,
        seconds: (2.4, 3.4),
        cooldown: 40.0,
        weight: 1.0,
        calm: true,
    }, // stretch
    Spec {
        need: Need::Head,
        seconds: (2.0, 2.8),
        cooldown: 45.0,
        weight: 1.0,
        calm: true,
    }, // yawn
    Spec {
        need: Need::Free,
        seconds: (5.0, 8.0),
        cooldown: 50.0,
        weight: 1.0,
        calm: true,
    }, // swingLegs
    Spec {
        need: Need::Head,
        seconds: (3.0, 5.0),
        cooldown: 25.0,
        weight: 1.2,
        calm: true,
    }, // lookAround
    Spec {
        need: Need::Free,
        seconds: (2.0, 3.0),
        cooldown: 30.0,
        weight: 1.0,
        calm: false,
    }, // scratch
    Spec {
        need: Need::Free,
        seconds: (1.8, 2.6),
        cooldown: 40.0,
        weight: 0.8,
        calm: false,
    }, // rubEyes
    Spec {
        need: Need::Head,
        seconds: (5.0, 8.0),
        cooldown: 60.0,
        weight: 0.8,
        calm: true,
    }, // doze
    Spec {
        need: Need::Free,
        seconds: (6.0, 9.0),
        cooldown: 50.0,
        weight: 1.0,
        calm: true,
    }, // read
    Spec {
        need: Need::Free,
        seconds: (4.0, 6.0),
        cooldown: 40.0,
        weight: 1.0,
        calm: true,
    }, // drink
    Spec {
        need: Need::Head,
        seconds: (4.0, 6.0),
        cooldown: 30.0,
        weight: 1.0,
        calm: false,
    }, // hum
    Spec {
        need: Need::Head,
        seconds: (4.0, 6.0),
        cooldown: 35.0,
        weight: 0.8,
        calm: false,
    }, // bubbles
    Spec {
        need: Need::Feet,
        seconds: (4.0, 6.0),
        cooldown: 40.0,
        weight: 0.8,
        calm: false,
    }, // yoyo
    Spec {
        need: Need::Feet,
        seconds: (4.0, 6.0),
        cooldown: 40.0,
        weight: 0.8,
        calm: false,
    }, // juggle
    Spec {
        need: Need::Feet,
        seconds: (4.5, 5.2),
        cooldown: 50.0,
        weight: 0.8,
        calm: false,
    }, // paperPlane
    Spec {
        need: Need::Feet,
        seconds: (5.0, 7.0),
        cooldown: 50.0,
        weight: 0.8,
        calm: false,
    }, // butterfly
    Spec {
        need: Need::Feet,
        seconds: (3.0, 3.6),
        cooldown: 35.0,
        weight: 0.8,
        calm: false,
    }, // kickStone
    Spec {
        need: Need::Feet,
        seconds: (3.0, 4.5),
        cooldown: 40.0,
        weight: 0.9,
        calm: false,
    }, // tinker
    Spec {
        need: Need::Feet,
        seconds: (1.6, 2.4),
        cooldown: 30.0,
        weight: 0.7,
        calm: false,
    }, // spin
    Spec {
        need: Need::Free,
        seconds: (5.0, 7.0),
        cooldown: 60.0,
        weight: 0.0,
        calm: true,
    }, // umbrella
    Spec {
        need: Need::Head,
        seconds: (4.0, 6.0),
        cooldown: 60.0,
        weight: 0.0,
        calm: true,
    }, // stargaze
    Spec {
        need: Need::Free,
        seconds: (3.0, 4.0),
        cooldown: 60.0,
        weight: 0.0,
        calm: true,
    }, // smellFlower
    Spec {
        need: Need::Free,
        seconds: (5.0, 7.0),
        cooldown: 60.0,
        weight: 0.0,
        calm: false,
    }, // petCat
    Spec {
        need: Need::Free,
        seconds: (4.0, 6.0),
        cooldown: 60.0,
        weight: 0.0,
        calm: false,
    }, // catchSnow
    Spec {
        need: Need::Head,
        seconds: (4.0, 6.0),
        cooldown: 60.0,
        weight: 0.0,
        calm: true,
    }, // moonGaze
    Spec {
        need: Need::Feet,
        seconds: (6.0, 8.0),
        cooldown: 60.0,
        weight: 0.0,
        calm: false,
    }, // kite
    Spec {
        need: Need::Free,
        seconds: (2.5, 3.5),
        cooldown: 60.0,
        weight: 0.0,
        calm: false,
    }, // heartHands
    Spec {
        need: Need::Head,
        seconds: (4.0, 6.0),
        cooldown: 60.0,
        weight: 0.0,
        calm: true,
    }, // sunglasses
    Spec {
        need: Need::Head,
        seconds: (5.0, 7.0),
        cooldown: 60.0,
        weight: 0.0,
        calm: false,
    }, // birdOnHead
    Spec {
        need: Need::Head,
        seconds: (5.0, 7.0),
        cooldown: 60.0,
        weight: 0.0,
        calm: false,
    }, // fireflies
    Spec {
        need: Need::Free,
        seconds: (3.5, 4.5),
        cooldown: 60.0,
        weight: 0.0,
        calm: false,
    }, // fish
    Spec {
        need: Need::Free,
        seconds: (2.5, 3.5),
        cooldown: 60.0,
        weight: 0.0,
        calm: false,
    }, // waveBye
];
pub const WORDS: &[(Trick, &[&str], &[&str])] = &[
    (
        Umbrella,
        &["雨", "rain", "raining", "rainy", "mưa", "hujan"],
        &[],
    ),
    (
        Stargaze,
        &[
            "星",
            "star",
            "stars",
            "starry",
            "ngôi sao",
            "những vì sao",
            "bầu trời sao",
            "bintang",
        ],
        &["星期", "明星", "歌星", "球星", "影星", "火星文"],
    ),
    (
        SmellFlower,
        &["花", "flower", "flowers", "blossom", "hoa", "bunga"],
        &[
            "花了",
            "花钱",
            "花錢",
            "花费",
            "花費",
            "花时间",
            "花時間",
            "花心",
            "花样",
            "花樣",
            "天花板",
            "花火",
            "烟花",
            "煙花",
            "火花",
            "花光",
        ],
    ),
    (
        PetCat,
        &["猫", "貓", "cat", "cats", "kitty", "mèo", "kucing"],
        &[],
    ),
    (
        CatchSnow,
        &["雪", "snow", "snowflake", "tuyết", "salju"],
        &[],
    ),
    (
        MoonGaze,
        &[
            "月",
            "moon",
            "moonlight",
            "trăng",
            "rembulan",
            "sinar bulan",
            "cahaya bulan",
            "terang bulan",
            "bulan purnama",
        ],
        &[
            "岁月",
            "歲月",
            "月曜",
            "个月",
            "個月",
            "月份",
            "每月",
            "毎月",
            "今月",
            "先月",
            "来月",
            "年月",
            "正月",
            "ヶ月",
            "か月",
            "月日",
            "一月",
            "二月",
            "三月",
            "四月",
            "五月",
            "六月",
            "七月",
            "八月",
            "九月",
            "十月",
            "十一月",
            "十二月",
            "0月",
            "1月",
            "2月",
            "3月",
            "4月",
            "5月",
            "6月",
            "7月",
            "8月",
            "9月",
        ],
    ),
    (
        Kite,
        &["风", "風", "wind", "gió", "angin"],
        &[
            "风格", "風格", "作风", "作風", "风险", "風險", "风光", "風光", "风景", "風景", "风度",
            "風度", "风俗", "風俗", "風呂", "風邪", "风邪",
        ],
    ),
    (
        HeartHands,
        &["爱", "愛", "心", "好き", "love", "heart", "yêu", "cinta"],
        &[
            "小心", "中心", "点心", "點心", "心理", "核心", "重心", "伤心", "傷心", "担心", "擔心",
            "心碎", "死心", "关心", "關心", "心痛", "灰心",
        ],
    ),
    (
        Sunglasses,
        &[
            "太阳",
            "太陽",
            "阳光",
            "陽光",
            "sun",
            "sunshine",
            "mặt trời",
            "matahari",
        ],
        &[],
    ),
    (
        BirdOnHead,
        &["鸟", "鳥", "bird", "birds", "chim", "burung"],
        &[],
    ),
    (
        Doze,
        &[
            "梦", "夢", "ゆめ", "dream", "dreams", "dreaming", "mơ", "mimpi",
        ],
        &[],
    ),
    (Yawn, &["夜", "night", "midnight", "đêm", "malam"], &[]),
    (
        Drink,
        &[
            "茶",
            "咖啡",
            "コーヒー",
            "coffee",
            "tea",
            "trà",
            "cà phê",
            "kopi",
            "teh",
        ],
        &[],
    ),
    (
        Read,
        &["书", "書", "book", "books", "sách", "buku"],
        &[
            "書く", "書い", "書か", "書き", "書け", "書こ", "秘书", "秘書", "书记", "書記", "书法",
            "書法",
        ],
    ),
    (
        Spin,
        &[
            "跳舞",
            "舞",
            "踊",
            "dance",
            "dancing",
            "nhảy múa",
            "khiêu vũ",
            "menari",
            "dansa",
        ],
        &["舞台", "鼓舞"],
    ),
    (
        WaveBye,
        &[
            "再见",
            "再見",
            "さよなら",
            "さようなら",
            "goodbye",
            "bye",
            "farewell",
            "tạm biệt",
            "selamat tinggal",
        ],
        &[],
    ),
    (
        Fireflies,
        &["光", "ひかり", "light", "glow", "ánh sáng", "cahaya"],
        &[
            "时光", "時光", "目光", "光是", "光阴", "光陰", "风光", "風光", "光临", "光臨", "光头",
            "光頭", "曝光", "眼光", "光棍", "观光", "觀光", "光荣", "光榮",
        ],
    ),
    (
        Fish,
        &["海", "sea", "ocean", "biển", "laut"],
        &["脑海", "腦海", "人海", "上海", "海报", "海報", "海誓山盟"],
    ),
];
