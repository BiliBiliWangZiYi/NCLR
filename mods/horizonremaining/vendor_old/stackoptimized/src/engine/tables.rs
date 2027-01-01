//! The default config and the texts as Rust text: a mod package ships only Rust and TOML.

pub const CONFIG: &str = r####"# StackOptimized for Horizon (Minecraft 26.3)
#
# This file is built into the mod. If config/stackoptimized.toml exists next to
# the server (or the game), the mod reads that file instead of this one.
# Changes apply after a server/game restart.
#
# IMPORTANT: players' Horizon clients should have the same mod with the same
# values, otherwise their inventories show vanilla stack sizes (the server
# still decides, so items don't dupe, but it looks wrong).
# Easiest: edit this file before building and give players the same .hnmod.

[settings]
# Print the table of applied sizes to the console (like Enable_Print_Console).
print_table = true
# false (default): the mod NEVER makes a stack smaller than it was
# (neither below vanilla nor below a size the mod has set before),
# because the game may cut stacks bigger than the new limit and items are lost.
# true: allow lowering (at your own risk, back up the world first).
allow_lowering = false

# Groups: a number from 1 to 99, or "default" (the vanilla size).
[groups]
shulker_boxes = "default"   # all shulker boxes
beds = "default"            # all beds
potions = "default"         # potions, splash, lingering
minecarts = "default"       # all minecarts
boats = "default"           # boats and rafts
banners = "default"         # all banners
music_discs = "default"     # all music discs
buckets = "default"         # ONLY the empty bucket (filled buckets are blocked, see below)
enchanted_books = "default" # blocked: the anvil eats the whole stack of books

# Single items: item id = size (1..99). These override the groups.
# You can write "minecraft:snowball", "snowball" or the old Bukkit name SNOWBALL.
[items]
# "minecraft:snowball" = 64
# "minecraft:ender_pearl" = 64
"####;

pub const I18N: &str = r####"en	uk	ru
# Commands
You don't have permission to use this command.	У тебе немає прав на цю команду.	У вас нет прав на эту команду.
Hold an item in your hand.	Візьми предмет у руку.	Возьмите предмет в руку.
Usage: /setmaxstacksize <1..99>	Як користуватися: /setmaxstacksize <1..99>	Использование: /setmaxstacksize <1..99>
{}: now {}, after a server restart {} ({})	{}: зараз {}, після перезапуску сервера {} ({})	{}: сейчас {}, после перезапуска сервера {} ({})
{}: now {}, after a server restart {}	{}: зараз {}, після перезапуску сервера {}	{}: сейчас {}, после перезапуска сервера {}
{}: saved, applies after a server restart	{}: збережено, діятиме після перезапуску сервера	{}: сохранено, вступит в силу после перезапуска сервера
{}: after a server restart {}	{}: після перезапуску сервера {}	{}: после перезапуска сервера {}
{} can't stack higher than {}: {}	{} не можна складати більше ніж по {}: {}	{} нельзя складывать больше чем по {}: {}
the size must be from 1 to {}	розмір має бути від 1 до {}	размер должен быть от 1 до {}
no more than {}	не більше {}	не больше {}
stays at least {} while allow_lowering = false (items in stacks bigger than the new size would be lost)	лишається щонайменше {}, поки allow_lowering = false (предмети в стаках, більших за новий розмір, пропали б)	остаётся не меньше {}, пока allow_lowering = false (предметы в стаках больше нового размера пропали бы)
this item can't stack higher: dupes or lost items	цей предмет не можна складати більше: дюпи або втрачені предмети	этот предмет нельзя складывать больше: дюпы или потерянные предметы
has durability: the engine refuses stackable damageable items	має міцність: рушій не приймає предмети з міцністю, що складаються	имеет прочность: движок не принимает складываемые предметы с прочностью
filled bucket: emptying it replaces the whole stack with one bucket	повне відро: якщо його вилити, увесь стак стане одним відром	полное ведро: если его вылить, весь стак станет одним ведром
bundle: putting items into a stack of bundles fills every bundle	мішечок: предмети, покладені в стак мішечків, наповнюють кожен мішечок	мешок: предметы, положенные в стак мешков, наполняют каждый мешок
enchanted book: the anvil consumes the whole stack of books	зачарована книга: ковадло забирає весь стак книг	зачарованная книга: наковальня забирает весь стак книг
enchanted books don't stack: the anvil takes the whole stack	зачаровані книги не складаються: ковадло забирає весь стак	зачарованные книги не складываются: наковальня забирает весь стак
no config folder	немає теки config	нет папки config
could not read {}: {}	не вдалося прочитати {}: {}	не удалось прочитать {}: {}
config/{} has an error ({}); fix the file by hand, then try again	у config/{} помилка ({}); виправте файл вручну і спробуйте ще раз	в config/{} ошибка ({}); исправьте файл вручную и попробуйте снова
could not write {}: {}	не вдалося записати {}: {}	не удалось записать {}: {}
# The menu
StackOptimized (after restart)	StackOptimized (після перезапуску)	StackOptimized (после перезапуска)
Shulker boxes	Шалкери	Шалкеры
Beds	Ліжка	Кровати
Potions	Зілля	Зелья
Enchanted books	Зачаровані книги	Зачарованные книги
Minecarts	Вагонетки	Вагонетки
Boats	Човни	Лодки
Banners	Прапори	Флаги
Music discs	Платівки	Пластинки
Empty bucket	Порожнє відро	Пустое ведро
vanilla	ванільний	ванильный
Now: {}	Зараз: {}	Сейчас: {}
After restart: {}	Після перезапуску: {}	После перезапуска: {}
Warning: {}	Увага: {}	Внимание: {}
Blocked: the anvil takes the whole stack	Заблоковано: ковадло забирає весь стак	Заблокировано: наковальня забирает весь стак
Filled buckets are blocked (lost items)	Повні відра заблоковано (втрачені предмети)	Полные вёдра заблокированы (потерянные предметы)
Left click: +1, right click: -1	ЛКМ: +1, ПКМ: -1	ЛКМ: +1, ПКМ: -1
Shift+left: +10, Shift+right: -10	Shift+ЛКМ: +10, Shift+ПКМ: -10	Shift+ЛКМ: +10, Shift+ПКМ: -10
Middle click or Q: remove (vanilla)	Середня кнопка або Q: прибрати (ванільний)	Средняя кнопка или Q: убрать (ванильный)
Click your own item below: add it	Клік по своєму предмету внизу: додати	Клик по своему предмету внизу: добавить
Changes apply after a server restart	Зміни діятимуть після перезапуску сервера	Изменения вступят в силу после перезапуска сервера
"####;
