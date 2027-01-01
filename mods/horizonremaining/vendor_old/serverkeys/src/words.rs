//! The client mod's own labels in the player's language. The server says which one with the
//! perks (`lang:en_us`); until it does, and on servers that don't, they are Ukrainian.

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

/// (Ukrainian, English, Russian).
const WORDS: &[(&str, &str, &str)] = &[
    ("Меню перків", "Perk menu", "Меню перков"),
    ("Ривок вперед", "Dash forward", "Рывок вперёд"),
    ("Ривок вгору", "Dash up", "Рывок вверх"),
    ("Вихід з тіла", "Leave body", "Выход из тела"),
    ("Якір чанків", "Chunk anchor", "Якорь чанков"),
    ("Копання 3×3 / 7×7", "Dig 3×3 / 7×7", "Копание 3×3 / 7×7"),
    ("Вирубка дерев", "Clear trees", "Вырубка деревьев"),
    ("Вирівняти землю", "Flatten ground", "Выровнять землю"),
    ("Відкрити склад", "Open storage", "Открыть склад"),
    ("Радіус", "Radius", "Радиус"),
    ("колесо миші", "mouse wheel", "колесо мыши"),
    ("Вівтар надчар", "Altar", "Алтарь"),
    ("Лабораторія", "Lab", "Лаборатория"),
    ("Покликати коня", "Call horse", "Позвать лошадь"),
    ("Сідельні сумки", "Saddlebags", "Седельные сумки"),
    ("Скинути перки", "Reset perks", "Сбросить перки"),
    ("Швидкість", "Speed", "Скорость"),
    ("м/с", "m/s", "м/с"),
    ("Стрибок", "Jump", "Прыжок"),
    ("бл.", "bl.", "бл."),
    ("Здоров'я", "Health", "Здоровье"),
    ("сердець", "hearts", "сердец"),
    ("Межа розведення", "Breeding limit", "Предел разведения"),
    ("ОП", "PP", "ОП"),
    ("досвіду", "XP", "опыта"),
    ("Esc: закрити", "Esc: close", "Esc: закрыть"),
    ("Рівень", "Level", "Уровень"),
    ("з", "of", "из"),
    ("Максимальний рівень", "Max level", "Максимальный уровень"),
    ("Куплено", "Bought", "Куплено"),
    ("Наступний рівень", "Next level", "Следующий уровень"),
    ("Ціна", "Price", "Цена"),
    ("Очки перків", "Perk points", "Очки перков"),
    ("Вивчено", "Learnt", "Изучено"),
    ("← → гілки · Esc: закрити", "← → branches · Esc: close", "← → ветки · Esc: закрыть"),
    ("Наведи на зірку, щоб побачити перк", "Hover a star to see its perk", "Наведи на звезду, чтобы увидеть перк"),
    // The Global Storage key and terminal.
    ("Пошук…", "Search…", "Поиск…"),
    ("Склад порожній: клацни свій предмет унизу", "Storage is empty: click an item of yours below", "Склад пуст: кликни свой предмет внизу"),
    ("Нічого не знайдено", "Nothing found", "Ничего не найдено"),
    ("видів", "kinds", "видов"),
    ("Покласти", "Deposit", "Положить"),
    ("У сховищі", "In storage", "В хранилище"),
    ("ст.", "stacks", "ст."),
    ("ЛКМ — стак · ПКМ — 1 шт.", "Left click: a stack · Right click: 1", "ЛКМ — стак · ПКМ — 1 шт."),
    ("Shift+клік — скільки влізе", "Shift+click: as many as fit", "Shift+клик — сколько влезет"),
    ("Сортування", "Sorting", "Сортировка"),
    ("ЛКМ — далі · ПКМ — назад", "Left click: next · Right click: back", "ЛКМ — дальше · ПКМ — назад"),
    ("Покласти на склад", "Put into storage", "Положить на склад"),
    ("ЛКМ — усе з інвентаря", "Left click: everything from the inventory", "ЛКМ — всё из инвентаря"),
    ("ПКМ — лише те, що вже є на складі", "Right click: only what storage already has", "ПКМ — только то, что уже есть на складе"),
    ("Або клік / Shift+клік по предмету внизу", "Or click / Shift+click an item below", "Или клик / Shift+клик по предмету внизу"),
    ("Просто друкуй: назва українською чи англійською", "Just type: a name in Ukrainian or English", "Просто печатай: название на украинском или английском"),
    ("@мод — лише предмети мода (@create)", "@mod: only that mod's items (@create)", "@мод — только предметы мода (@create)"),
    ("ПКМ або Delete — очистити", "Right click or Delete: clear", "ПКМ или Delete — очистить"),
    ("К-сть", "Count", "Кол-во"),
    ("А-Я", "A-Z", "А-Я"),
    ("Мод", "Mod", "Мод"),
    ("за кількістю", "by count", "по количеству"),
    ("за назвою (А-Я)", "by name (A-Z)", "по названию (А-Я)"),
    ("за модом", "by mod", "по моду"),
];

/// `uk` in the player's language (as it is when not listed).
pub fn t(uk: &'static str) -> &'static str {
    let lang = LANG.load(Ordering::Relaxed);
    if lang == 0 {
        return uk;
    }
    WORDS.iter().find(|w| w.0 == uk).map_or(uk, |w| if lang == 1 { w.1 } else { w.2 })
}

/// The card's "now" line (green) and "next" line (aqua), in any of the languages.
pub fn is_now(part: &str) -> bool {
    ["Зараз:", "Now:", "Сейчас:"].iter().any(|p| part.starts_with(p))
}

pub fn is_next(part: &str) -> bool {
    ["Далі:", "Дає:", "Next:", "Gives:", "Далее:", "Даёт:"].iter().any(|p| part.starts_with(p))
}
