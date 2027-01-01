//! The mod's texts in the game's language: written in Ukrainian in the code, with English and
//! Russian here. Any language but Ukrainian, Russian and Belarusian is shown in English.

use std::sync::atomic::{AtomicU8, Ordering};

/// 0 Ukrainian, 1 English, 2 Russian.
static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set(code: &str) {
    let lang = match code.split(['_', '-']).next().unwrap_or("").to_ascii_lowercase().as_str() {
        "uk" => 0,
        "ru" | "be" => 2,
        _ => 1,
    };
    LANG.store(lang, Ordering::Relaxed);
}

/// (Ukrainian, English, Russian). `{}` stands for a value.
const WORDS: &[(&str, &str, &str)] = &[
    ("Вимкнено", "Off", "Выключено"),
    ("Один блок", "Single block", "Один блок"),
    ("Лінія", "Line", "Линия"),
    ("Стіна", "Wall", "Стена"),
    ("Підлога", "Floor", "Пол"),
    ("Куб", "Cube", "Куб"),
    ("Діагональна лінія", "Diagonal line", "Диагональная линия"),
    ("Діагональна стіна", "Diagonal wall", "Диагональная стена"),
    ("Схил", "Slope", "Склон"),
    ("Коло", "Circle", "Круг"),
    ("Циліндр", "Cylinder", "Цилиндр"),
    ("Сфера", "Sphere", "Сфера"),
    ("Заповнено", "Filled", "Заполнено"),
    ("Порожнисто", "Hollow", "Пусто внутри"),
    ("Куб: суцільний", "Cube: solid", "Куб: сплошной"),
    ("Куб: порожній", "Cube: hollow", "Куб: пустой"),
    ("Куб: каркас", "Cube: frame", "Куб: каркас"),
    ("Підйом: коротке ребро", "Rise: short edge", "Подъём: короткий край"),
    ("Підйом: довге ребро", "Rise: long edge", "Подъём: длинный край"),
    ("Від кута", "From a corner", "От угла"),
    ("Від центру", "From the centre", "От центра"),
    ("вимк.", "off", "выкл."),
    ("X і Z", "X and Z", "X и Z"),
    ("Дзеркало: {}", "Mirror: {}", "Зеркало: {}"),
    ("Масив: вимк.", "Array: off", "Массив: выкл."),
    ("Масив: {} копій", "Array: {} copies", "Массив: {} копий"),
    ("Проміжок: {}", "Gap: {}", "Промежуток: {}"),
    ("Радіально: вимк.", "Radial: off", "Радиально: выкл."),
    ("Радіально: {}", "Radial: {}", "Радиально: {}"),
    ("Центр сюди", "Centre here", "Центр сюда"),
    ("Центр дзеркала тут", "The mirror's centre is here", "Центр зеркала здесь"),
    ("«{}» ще не відкрито", "\"{}\" is not open yet", "«{}» ещё не открыто"),
    ("Режим: {}", "Mode: {}", "Режим: {}"),
    ("Меню не відкривається поверх цього екрана", "The menu can't open over this screen", "Меню не открывается поверх этого экрана"),
    ("Побудову скасовано", "Shape dropped", "Построение отменено"),
    ("Забагато блоків: {} (можна {})", "Too many blocks: {} (at most {})", "Слишком много блоков: {} (можно {})"),
    ("Сервер не має Effortless Building", "This server has no Effortless Building", "На сервере нет Effortless Building"),
    ("{} блоків", "{} blocks", "{} блоков"),
    ("клік {}/{}", "click {}/{}", "клик {}/{}"),
    ("(візьміть блок у руку)", "(hold a block)", "(возьмите блок в руку)"),
    ("є {}", "have {}", "есть {}"),
    ("[випадково з хотбару]", "[random from the hotbar]", "[случайно из хотбара]"),
    ("дзеркало {}", "mirror {}", "зеркало {}"),
    ("масив ×{}", "array ×{}", "массив ×{}"),
    ("радіально ×{}", "radial ×{}", "радиально ×{}"),
    ("(центр: «Центр сюди» у меню)", "(centre: \"Centre here\" in the menu)", "(центр: «Центр сюда» в меню)"),
    ("Закрито: {}", "Locked: {}", "Закрыто: {}"),
    ("Відкриває перк «Будівельник»", "The perk \"Builder\" opens them", "Открывает перк «Строитель»"),
    ("Скасувати", "Undo", "Отменить"),
    ("Повернути", "Redo", "Вернуть"),
    ("Випадково: {}", "Random: {}", "Случайно: {}"),
    ("так", "yes", "да"),
    ("ні", "no", "нет"),
    ("Кожен блок — випадковий з хотбару", "Each block is a random one of the hotbar", "Каждый блок — случайный из хотбара"),
    ("Блок з руки", "The block in hand", "Блок из руки"),
    // What the server answers (`core::protocol::Say`).
    ("Модифікатори (дзеркало, масив) вам ще не відкрито", "The modifiers (mirror, array) are not open to you yet", "Модификаторы (зеркало, массив) вам ещё не открыты"),
    ("Попередня побудова ще триває", "The last build is still going", "Предыдущая постройка ещё идёт"),
    ("Задалеко", "Too far", "Слишком далеко"),
    ("Центр дзеркала задалеко", "The mirror's centre is too far", "Центр зеркала слишком далеко"),
    ("Крок масиву завеликий", "The array's step is too big", "Шаг массива слишком большой"),
    ("У хотбарі немає блоків", "No blocks in the hotbar", "В хотбаре нет блоков"),
    ("У руці не блок", "That is not a block", "В руке не блок"),
    ("Блоки Create ставте вручну", "Place Create's blocks by hand", "Блоки Create ставьте вручную"),
    ("Нічого повертати", "Nothing to redo", "Нечего возвращать"),
    ("Нічого скасовувати", "Nothing to undo", "Нечего отменять"),
    ("Поставлено блоків: {}", "Blocks placed: {}", "Поставлено блоков: {}"),
    ("Поставлено блоків: {}, не вистачило: {}", "Blocks placed: {}, short of: {}", "Поставлено блоков: {}, не хватило: {}"),
    ("Повернуто блоків: {}", "Blocks put back: {}", "Возвращено блоков: {}"),
    ("Скасовано блоків: {}", "Blocks undone: {}", "Отменено блоков: {}"),
];

fn pick(uk: &str, lang: u8) -> &str {
    if lang == 0 {
        return uk;
    }
    WORDS.iter().find(|w| w.0 == uk).map_or(uk, |w| if lang == 1 { w.1 } else { w.2 })
}

/// `uk` in the game's language (as it is when not listed).
pub fn t(uk: &'static str) -> &'static str {
    pick(uk, LANG.load(Ordering::Relaxed))
}

/// `uk` in the game's language with each `{}` filled in, in order.
pub fn f(uk: &str, values: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut parts = pick(uk, LANG.load(Ordering::Relaxed)).split("{}");
    out.push_str(parts.next().unwrap_or(""));
    for (i, p) in parts.enumerate() {
        if let Some(v) = values.get(i) {
            out.push_str(&v.to_string());
        }
        out.push_str(p);
    }
    out
}
