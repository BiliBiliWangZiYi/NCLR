//! The mod's texts in the game's language. They are written in English in the code; Ukrainian and
//! Russian (also for Belarusian) are here, any other language shows the English.

use std::sync::atomic::{AtomicU8, Ordering};

/// 0 English, 1 Ukrainian, 2 Russian.
static LANG: AtomicU8 = AtomicU8::new(0);

/// Takes the game's language; true when it is another than before.
pub fn set(code: &str) -> bool {
    let lang = match code.split(['_', '-']).next().unwrap_or("").to_ascii_lowercase().as_str() {
        "uk" => 1,
        "ru" | "be" => 2,
        _ => 0,
    };
    LANG.swap(lang, Ordering::Relaxed) != lang
}

/// (English, Ukrainian, Russian). `{}` stands for a value, in the same order in each.
const WORDS: &[(&str, &str, &str)] = &[
    ("Nether", "Незер", "Незер"),
    ("Overworld", "Верхній світ", "Верхний мир"),
    ("End", "Край", "Край"),
    ("Death", "Смерть", "Смерть"),
    ("Spawn", "Спавн", "Спавн"),
    ("Bed", "Ліжко", "Кровать"),
    ("Waypoint", "Мітка", "Метка"),
    ("Add this waypoint", "Додати цю мітку", "Добавить эту метку"),
    (" [Import]", " [Додати]", " [Добавить]"),
    ("Could not share: {}", "Не вдалося поділитися: {}", "Не удалось поделиться: {}"),
    ("A map region file could not be read: it is left as it is, that part of the map is not updated", "Файл ділянки карти не читається: він лишається як є, ця частина карти не оновлюється", "Файл участка карты не читается: он остаётся как есть, эта часть карты не обновляется"),
    ("Waypoint \"{}\" shared in chat: press M to add it", "У чаті поділилися міткою «{}»: відкрийте карту, щоб додати її", "В чате поделились меткой «{}»: откройте карту, чтобы добавить её"),
    ("Nothing to import", "Нема чого додавати", "Нечего добавлять"),
    ("Waypoint added", "Мітку додано", "Метка добавлена"),
    ("{} waypoints added", "Додано міток: {}", "Добавлено меток: {}"),
    ("Added \"{}\"", "Додано «{}»", "Добавлено «{}»"),
    ("Added \"{}\" ({})", "Додано «{}» ({})", "Добавлено «{}» ({})"),
    ("That waypoint is not waiting any more (added, dropped, or from an earlier session)", "Цієї мітки вже немає серед нових (додана, відкинута або з минулого сеансу)", "Этой метки уже нет среди новых (добавлена, отклонена или из прошлого сеанса)"),
    ("The map opens with the perk \"Cartographer\"", "Карту й мінікарту відкриває перк «Картограф»", "Карту и миникарту открывает перк «Картограф»"),
    ("Click: edit this waypoint", "Клік: змінити цю мітку", "Клик: изменить эту метку"),
    ("Drag: move   Wheel: zoom   Right-click: waypoint   Space: me", "Тягнути: рух   Колесо: масштаб   ПКМ: мітка   Пробіл: до мене", "Тянуть: сдвиг   Колесо: масштаб   ПКМ: метка   Пробел: ко мне"),
    ("Save everything explored on this layer as a picture", "Зберегти всю розвідану карту як картинку", "Сохранить всю разведанную карту как картинку"),
    ("Waypoints ({})", "Мітки ({})", "Метки ({})"),
    ("Waypoints ({} of {})", "Мітки ({} з {})", "Метки ({} из {})"),
    ("Clear the search", "Очистити пошук", "Очистить поиск"),
    ("Search", "Пошук", "Поиск"),
    ("Type to find waypoints by name. Esc or x: clear", "Друкуйте назву мітки. Esc або x: очистити", "Печатайте название метки. Esc или x: очистить"),
    ("Right-click the map", "ПКМ по карті", "ПКМ по карте"),
    ("No waypoint by that name", "Мітки з такою назвою немає", "Метки с таким названием нет"),
    ("Add", "Дод.", "Доб."),
    ("Shared in chat: {} in the {}", "Поділилися в чаті: {} ({})", "Поделились в чате: {} ({})"),
    ("Delete this waypoint", "Видалити цю мітку", "Удалить эту метку"),
    ("Beam on: click to hide it", "Промінь видно: клік, щоб сховати", "Луч виден: клик, чтобы скрыть"),
    ("Beam off: click to show it", "Промінь сховано: клік, щоб показати", "Луч скрыт: клик, чтобы показать"),
    ("Temporary: it deletes itself when you get there   Click: go there   Right-click: edit", "Тимчасова: зникне, коли дійдете   Клік: показати   ПКМ: змінити", "Временная: исчезнет, когда дойдёте   Клик: показать   ПКМ: изменить"),
    ("Click: go there   Right-click: rename, colour, move, hide, track, link, share", "Клік: показати   ПКМ: назва, колір, місце, сховати, стежити, поділитися", "Клик: показать   ПКМ: название, цвет, место, скрыть, следить, поделиться"),
    ("In the {}: click to edit", "{}: клік, щоб змінити", "{}: клик, чтобы изменить"),
    ("Move here", "Сюди", "Сюда"),
    ("Move this waypoint to where you stand", "Перенести мітку туди, де ви стоїте", "Перенести метку туда, где вы стоите"),
    ("Show", "Показати", "Показать"),
    ("Show it on the maps and in the world again", "Знову показувати на картах і у світі", "Снова показывать на картах и в мире"),
    ("Hide", "Сховати", "Скрыть"),
    ("Keep it in the list, off the maps and the world", "Лишити в списку, але не показувати на картах і у світі", "Оставить в списке, но не показывать на картах и в мире"),
    ("Untrack", "Не вести", "Не вести"),
    ("Stop the direction arrow", "Прибрати стрілку напрямку", "Убрать стрелку направления"),
    ("Track", "Вести", "Вести"),
    ("Point the direction arrow at the top of the screen to it", "Стрілка вгорі екрана показуватиме на неї", "Стрелка вверху экрана будет показывать на неё"),
    ("Link", "Портал", "Портал"),
    ("Create linked waypoint in the {} (portal planning)", "Створити парну мітку для порталу ({})", "Создать парную метку для портала ({})"),
    ("Only between the Overworld and the Nether", "Лише між Верхнім світом і Незером", "Только между Верхним миром и Незером"),
    ("Share", "У чат", "В чат"),
    ("Send this waypoint to the chat", "Надіслати цю мітку в чат", "Отправить эту метку в чат"),
    ("Delete", "Видалити", "Удалить"),
    ("Beam: On", "Промінь: так", "Луч: да"),
    ("Beam: Off", "Промінь: ні", "Луч: нет"),
    ("Beam on: a coloured beam stands here in the world. Click to hide it", "Тут у світі стоїть кольоровий промінь. Клік, щоб сховати", "Здесь в мире стоит цветной луч. Клик, чтобы скрыть"),
    ("Beam off: no beam in the world for this one. Click to show it", "Променя у світі немає. Клік, щоб показати", "Луча в мире нет. Клик, чтобы показать"),
    ("Temporary: On", "Тимчасова: так", "Временная: да"),
    ("Temporary: Off", "Тимчасова: ні", "Временная: нет"),
    ("Temporary: it deletes itself when you get within 3 blocks of it", "Тимчасова: зникне, коли підійдете на 3 блоки", "Временная: исчезнет, когда подойдёте на 3 блока"),
    ("Make it temporary: it deletes itself when you get there", "Зробити тимчасовою: зникне, коли дійдете", "Сделать временной: исчезнет, когда дойдёте"),
    ("Where you stand", "Де ви стоїте", "Где вы стоите"),
    ("The name: type it", "Назва: друкуйте", "Название: печатайте"),
    ("Icon: click to close the picker", "Значок: клік, щоб закрити вибір", "Значок: клик, чтобы закрыть выбор"),
    ("Icon: click to choose a shape, an item or a mob's face", "Значок: клік, щоб вибрати фігуру, предмет або моба", "Значок: клик, чтобы выбрать фигуру, предмет или моба"),
    ("Click: this icon   Type: search   Enter: the first found   Esc: close", "Клік: вибрати   Друкувати: пошук   Enter: перший   Esc: закрити", "Клик: выбрать   Печатать: поиск   Enter: первый   Esc: закрыть"),
    ("Diamond", "Ромб", "Ромб"),
    ("Home", "Дім", "Дом"),
    ("Star", "Зірка", "Звезда"),
    ("Flag", "Прапорець", "Флажок"),
    ("Portal", "Портал", "Портал"),
    ("Skull", "Череп", "Череп"),
    ("Pin", "Шпилька", "Булавка"),
    ("Heart", "Серце", "Сердце"),
    ("Pickaxe", "Кайло", "Кирка"),
    ("Cross", "Хрестик", "Крестик"),
    ("Default", "Звичайний", "Обычный"),
    ("Search icons", "Пошук значків", "Поиск значков"),
    ("Default (diamond, a cross for a death)", "Звичайний (ромб, для смерті хрестик)", "Обычный (ромб, для смерти крестик)"),
    ("Loading items...", "Завантаження предметів...", "Загрузка предметов..."),
    ("Nothing found", "Нічого не знайдено", "Ничего не найдено"),
    ("{} icons", "Значків: {}", "Значков: {}"),
    ("N", "Пн", "С"),
    ("NE", "ПнСх", "СВ"),
    ("E", "Сх", "В"),
    ("SE", "ПдСх", "ЮВ"),
    ("S", "Пд", "Ю"),
    ("SW", "ПдЗх", "ЮЗ"),
    ("W", "Зх", "З"),
    ("NW", "ПнЗх", "СЗ"),
    ("{}m", "{} м", "{} м"),
    ("{}km", "{} км", "{} км"),
    ("Exporting {} x {} px: {}%", "Збереження {} x {} пікс.: {}%", "Сохранение {} x {} пикс.: {}%"),
    ("Export stopped", "Збереження зупинено", "Сохранение остановлено"),
    ("Nothing explored here yet", "Тут ще нічого не розвідано", "Здесь ещё ничего не разведано"),
    ("Too wide to export: {} blocks across (at most {})", "Надто велика карта: {} блоків завширшки (можна {})", "Слишком большая карта: {} блоков в ширину (можно {})"),
    ("Export stopped: the layer changed", "Збереження зупинено: змінився шар", "Сохранение остановлено: сменился слой"),
    ("Export stopped: the picture would be over 64 MiB", "Збереження зупинено: картинка була б понад 64 МіБ", "Сохранение остановлено: картинка была бы больше 64 МиБ"),
    ("Map saved: {} in the game folder ({} x {} px, {} KiB)", "Карту збережено: {} у теці гри ({} x {} пікс., {} КіБ)", "Карта сохранена: {} в папке игры ({} x {} пикс., {} КиБ)"),
    ("Could not write {}", "Не вдалося записати {}", "Не удалось записать {}"),
    ("\"{}\" is where you stand now", "«{}» тепер там, де ви стоїте", "«{}» теперь там, где вы стоите"),
    ("Shared \"{}\" to chat", "«{}» надіслано в чат", "«{}» отправлено в чат"),
    ("Linked waypoint \"{}\" in the {}", "Парна мітка «{}»: {}", "Парная метка «{}»: {}"),
    ("Only from where you stand (~ ~5 ~-3): {}", "Лише відносно себе (~ ~5 ~-3): {}", "Только относительно себя (~ ~5 ~-3): {}"),
    ("The name's closing \" is missing", "Бракує другої лапки \" після назви", "Нет второй кавычки \" после названия"),
    ("Usage: {}", "Так: {}", "Так: {}"),
    ("A name is needed. Usage: {}", "Потрібна назва. Так: {}", "Нужно название. Так: {}"),
    ("Not a dimension: {} (overworld, nether, end or an id)", "Немає такого виміру: {} (overworld, nether, end або id)", "Нет такого измерения: {} (overworld, nether, end или id)"),
];

fn pick(en: &str) -> &str {
    let lang = LANG.load(Ordering::Relaxed);
    if lang == 0 {
        return en;
    }
    WORDS.iter().find(|w| w.0 == en).map_or(en, |w| if lang == 1 { w.1 } else { w.2 })
}

/// `en` in the game's language (as it is when not listed).
pub fn t(en: &'static str) -> &'static str {
    pick(en)
}

/// `en` in the game's language with each `{}` filled in, in order.
pub fn f(en: &str, values: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut parts = pick(en).split("{}");
    out.push_str(parts.next().unwrap_or(""));
    for (i, p) in parts.enumerate() {
        if let Some(v) = values.get(i) {
            out.push_str(&v.to_string());
        }
        out.push_str(p);
    }
    out
}

/// `name` is `en` in one of the languages.
pub fn is_any(name: &str, en: &str) -> bool {
    name == en || WORDS.iter().any(|w| w.0 == en && (w.1 == name || w.2 == name))
}

#[cfg(test)]
mod tests {
    #[test]
    fn values_match() {
        for w in super::WORDS {
            let n = w.0.matches("{}").count();
            assert_eq!((w.1.matches("{}").count(), w.2.matches("{}").count()), (n, n), "{}", w.0);
        }
    }
}

/// Biome names by id, as the game translates them, and the ids still to ask it about.
static BIOMES: std::sync::Mutex<(Vec<(String, String)>, Vec<String>)> = std::sync::Mutex::new((Vec::new(), Vec::new()));

/// The biome's name in the game's language (its id's words until [`learn`] has asked the game).
pub fn biome(id: &str) -> String {
    let mut b = BIOMES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, name)) = b.0.iter().find(|(k, _)| k == id) {
        return name.clone();
    }
    if !b.1.iter().any(|k| k == id) {
        b.1.push(id.to_owned());
    }
    crate::radar::pretty(id)
}

/// Asks the game for the names [`biome`] lacked.
pub fn learn(host: &dyn mod_api::ClientHost) {
    let mut b = BIOMES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for id in std::mem::take(&mut b.1) {
        let name = host.translate(&format!("biome.{}", id.replace(':', "."))).unwrap_or_else(|| crate::radar::pretty(&id));
        b.0.push((id, name));
    }
}

/// The language changed: every name is asked for again.
pub fn forget_names() {
    BIOMES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).0.clear();
}
