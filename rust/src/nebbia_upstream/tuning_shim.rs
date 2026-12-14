// Zero-dependency shim for upstream `folia-visualizer::tuning` (Manifest / Item / Values).

#[derive(Clone, Copy, Debug)]
pub struct Choice {
    pub value: &'static str,
    pub label_key: &'static str,
    pub requires: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub enum NumberFormat {
    Times { base: f32 },
    Percent { scale: f32, signed: bool },
    Pixels { decimals: usize, signed: bool },
    Degrees,
    Seconds,
}

#[derive(Clone, Copy, Debug)]
pub enum Item {
    Slider {
        key: &'static str,
        label_key: &'static str,
        hint_key: Option<&'static str>,
        min: f32,
        max: f32,
        step: f32,
        default: f32,
    },
    Switch {
        key: &'static str,
        label_key: &'static str,
        hint_key: Option<&'static str>,
        default: bool,
    },
    Member {
        key: &'static str,
        option: &'static str,
        label_key: &'static str,
        default_on: bool,
    },
    Select {
        key: &'static str,
        label_key: &'static str,
        hint_key: Option<&'static str>,
        options: &'static [Choice],
        default: &'static str,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Group {
    pub id: &'static str,
    pub title_key: &'static str,
    pub foot_key: Option<&'static str>,
    pub items: &'static [Item],
}

#[derive(Clone, Copy)]
pub struct Manifest {
    pub table: &'static str,
    pub quick: &'static [Item],
    pub groups: &'static [Group],
    pub reset_key: Option<&'static str>,
    pub disabled: Option<fn(Item, &Values) -> bool>,
    pub format: Option<fn(&'static str) -> Option<NumberFormat>>,
    pub allow_empty: &'static [&'static str],
    pub number_formats: &'static [(&'static str, NumberFormat)],
    pub disabled_when: Option<fn(Item, &Values) -> bool>,
    pub choice_defaults: &'static [(&'static str, &'static str, &'static str, &'static str)],
    pub choice_labels: &'static [(&'static str, &'static str, &'static str, &'static str)],
    pub hidden_choices: &'static [(&'static str, &'static str, &'static str)],
}

impl Manifest {
    pub fn plain(table: &'static str, quick: &'static [Item], groups: &'static [Group]) -> Self {
        Self {
            table,
            quick,
            groups,
            reset_key: None,
            disabled: None,
            format: None,
            allow_empty: &[],
            number_formats: &[],
            disabled_when: None,
            choice_defaults: &[],
            choice_labels: &[],
            hidden_choices: &[],
        }
    }

    pub fn items(&self) -> impl Iterator<Item = Item> + '_ {
        self.quick
            .iter()
            .copied()
            .chain(self.groups.iter().flat_map(|g| g.items.iter().copied()))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Values;

impl Values {
    pub fn fingerprint(&self) -> u64 {
        0
    }

    pub fn number(&self, manifest: Manifest, key: &str) -> f32 {
        for item in manifest.items() {
            if let Item::Slider { key: k, default, .. } = item
                && k == key
            {
                return default;
            }
        }
        0.0
    }

    pub fn flag(&self, manifest: Manifest, key: &str) -> bool {
        for item in manifest.items() {
            if let Item::Switch { key: k, default, .. } = item
                && k == key
            {
                return default;
            }
        }
        false
    }

    pub fn choice(&self, manifest: Manifest, key: &str) -> &'static str {
        for item in manifest.items() {
            if let Item::Select { key: k, default, .. } = item
                && k == key
            {
                return default;
            }
        }
        ""
    }

    pub fn member(&self, manifest: Manifest, key: &str, option: &str) -> bool {
        for item in manifest.items() {
            if let Item::Member { key: k, option: o, default_on, .. } = item
                && k == key
                && o == option
            {
                return default_on;
            }
        }
        false
    }

    pub fn hash_key(&self) -> u64 {
        0xAEBB_1A01
    }
}
