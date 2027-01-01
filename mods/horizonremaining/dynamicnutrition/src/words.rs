//! What a food's name and its tags say about it, for foods nobody gave values.
use crate::nutrient::Set;
use crate::words_data::*;

const PROTEIN_FAT: Set = 0b00110;

/// The nutrients of a name such as `beef_stew` or a tag path such as `foods/raw_fish`; none when no
/// word in it is known. The last known word decides, and a dish takes its ingredient's too.
pub fn of_name(path: &str) -> Set {
    let parts: Vec<&str> = path.split(['_', '/']).collect();
    let mut part_of_food = 0;
    for (index, part) in parts.iter().enumerate().rev() {
        let found = of_word(part);
        if found == 0 {
            continue;
        }
        if PART_WORDS.contains(part) {
            if part_of_food == 0 {
                part_of_food = found;
            }
            continue;
        }
        if DISH_WORDS.contains(part) {
            let ingredient = parts[..index]
                .iter()
                .rev()
                .filter(|word| !DISH_WORDS.contains(word))
                .map(|word| of_word(word))
                .find(|set| *set != 0);
            return found | ingredient.unwrap_or(0);
        }
        return found;
    }
    if part_of_food != 0 {
        return part_of_food;
    }
    if parts.len() > 1 && ANIMAL_PREFIXES.contains(&parts[0]) {
        return PROTEIN_FAT;
    }
    0
}

fn of_last_word(path: &str) -> Set {
    of_word(path.rsplit(['_', '/']).next().unwrap_or(""))
}

fn of_word(part: &str) -> Set {
    let exact = exact_word(part);
    if exact != 0 || NOT_COMPOUNDS.contains(&part) {
        return exact;
    }
    let mut word = part;
    if part.len() > 6
        && let Some(short) = part.strip_suffix("item")
    {
        word = short;
        let exact = exact_word(word);
        if exact != 0 {
            return exact;
        }
    }
    // `beefcooked`: whatever animal comes first.
    for state in GLUED_STATES {
        if let Some(animal) = word.strip_suffix(state)
            && animal.len() >= 3
            && animal != "pre"
        {
            let found = of_word(animal);
            return if found == 0 { PROTEIN_FAT } else { found };
        }
    }
    // `applepie`: the longest known word it ends in.
    for start in 1..=word.len().saturating_sub(3) {
        let Some(tail) = word.get(start..) else {
            continue;
        };
        if tail.len() < 4 && !SHORT_SUFFIXES.contains(&tail) {
            break;
        }
        if NOT_COMPOUNDS.contains(&tail) {
            continue;
        }
        let found = exact_word(tail);
        if found != 0 {
            return found;
        }
    }
    0
}

fn exact_word(part: &str) -> Set {
    let known = |word: &str| {
        let group = WORDS.iter().find(|(_, words)| words.contains(&word));
        group.map(|(set, _)| *set)
    };
    let ending = |least: usize, end: &str| (part.len() > least).then(|| part.strip_suffix(end))?;
    known(part)
        .or_else(|| known(&format!("{}y", ending(4, "ies")?)))
        .or_else(|| known(ending(3, "es")?))
        .or_else(|| known(ending(3, "s").filter(|_| !part.ends_with("ss"))?))
        .unwrap_or(0)
}

/// The nutrients of an item by its tags: a known tag first, then the names of the others. Only the
/// `c:foods/` and `c:drinks/` kind counts for what cannot be eaten.
pub fn of_tags(tags: &[String], path: &str, edible: bool) -> Set {
    let has = |tag: &str| tags.iter().any(|own| own == tag);
    if let Some((set, _)) = TAG_RULES.iter().find(|(_, ids)| ids.iter().any(|id| has(id))) {
        return *set;
    }
    let named = of_tag_names(tags, edible);
    if named != 0 || !has("c:foods") {
        return named;
    }
    match of_name(path) {
        0 => 1,
        set => set,
    }
}

fn of_tag_names(tags: &[String], edible: bool) -> Set {
    let (mut food, mut folders, mut flat, mut other) = (vec![], vec![], vec![], vec![]);
    for id in tags {
        let Some((namespace, path)) = id.split_once(':') else {
            continue;
        };
        let last = path.rsplit('/').next().unwrap_or(path);
        if namespace != "c" && namespace != "forge" {
            if !last.ends_with("seed") && !last.ends_with("seeds") {
                other.push(last);
            }
        } else if let Some((folder, rest)) = path.split_once('/') {
            if namespace == "c" && (folder == "foods" || folder == "drinks") {
                food.push(rest);
            } else if FOOD_FOLDERS.contains(&folder) {
                folders.push(last);
            }
        } else {
            flat.push(path);
        }
    }
    let first = |mut names: Vec<&str>, of: fn(&str) -> Set| {
        names.sort_unstable();
        names.into_iter().map(of).find(|set| *set != 0)
    };
    first(food, of_name)
        .or_else(|| first(folders, of_name))
        .or_else(|| edible.then(|| first(flat, of_last_word))?)
        .or_else(|| edible.then(|| first(other, of_last_word))?)
        .unwrap_or(0)
}

/// Names of what a food may be a serving or a kind of, the likeliest first: `stew_cup` may be `stew`.
pub fn stems(path: &str) -> Vec<String> {
    let shorter = |path: &str| -> Vec<String> {
        let cuts = path.rmatch_indices('_').filter(|(cut, _)| *cut > 0);
        cuts.map(|(cut, _)| path[..cut].to_owned()).collect()
    };
    let mut stems = vec![format!("{path}_block")];
    stems.extend(shorter(path));
    let served = SERVED_IN.iter().filter_map(|lead| path.strip_prefix(lead));
    for rest in served.filter(|rest| !rest.is_empty()) {
        stems.push(rest.to_owned());
        stems.extend(shorter(rest));
    }
    stems
}

/// Whether `name` is `stem` in a cup, on a plate or in slices, rather than another food.
pub fn is_serving(name: &str, stem: &str) -> bool {
    if let Some(rest) = name.strip_prefix(stem).and_then(|rest| rest.strip_prefix('_')) {
        return rest.split('_').all(|word| SERVING_WORDS.contains(&word));
    }
    SERVED_IN.iter().any(|lead| name.strip_prefix(lead) == Some(stem))
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: Set = 1;
    const P: Set = 2;
    const F: Set = 4;
    const V: Set = 8;
    const M: Set = 16;

    #[test]
    fn a_name_is_read_from_its_last_word() {
        let cases = [
            ("raw_cod", P | M),
            ("beef_stew", C | V | M | P | F),
            ("applepie", C | F),
            ("strawberries", C | V),
            ("grilled_yak", P | F),
            ("yakcooked", P | F),
            ("coconut_oil", F | M),
            ("oil", F),
            ("slime", 0),
            ("rock", 0),
            ("chicken_soup_tea", M | P | F),
        ];
        for (name, want) in cases {
            assert_eq!(of_name(name), want, "{name}");
        }
    }

    #[test]
    fn tags_go_by_rule_then_by_name() {
        let tags = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        assert_eq!(of_tags(&tags(&["c:foods", "c:foods/soup"]), "x", true), C | V | M);
        assert_eq!(of_tags(&tags(&["c:foods/cheese"]), "x", false), P | F);
        assert_eq!(of_tags(&tags(&["c:foods"]), "odd", true), C);
        assert_eq!(of_tags(&tags(&["minecraft:fishes"]), "x", true), P | M);
        assert_eq!(of_tags(&tags(&["minecraft:fishes"]), "x", false), 0);
        assert_eq!(of_tags(&tags(&["mod:bean_seeds"]), "x", true), 0);
    }

    #[test]
    fn a_serving_names_its_food() {
        let found = stems("cup_of_pea_soup");
        assert_eq!(
            found,
            ["cup_of_pea_soup_block", "cup_of_pea", "cup_of", "cup", "pea_soup", "pea"]
        );
        assert!(is_serving("mushroom_stew_cup", "mushroom_stew"));
        assert!(is_serving("cup_of_pea_soup", "pea_soup"));
        assert!(!is_serving("mushroom_stew_deluxe", "mushroom_stew"));
    }
}
