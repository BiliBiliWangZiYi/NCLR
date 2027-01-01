//! `/dynamicnutrition`: read and set a player's levels, and look into the table.
use mod_api::{
    Command, CommandArgumentValue, CommandInvocation, Flow, Host, PlayerRef, RegisterCommandsEvent,
    RunModCommandEvent, ServerHost, Text,
};

use crate::nutrient::{ALL, COUNT, NOTHING, Status, by_name};
use crate::state::Nutrition;
use crate::{ID, server, settings, text};

const OPERATOR: u8 = 2;

pub fn register(event: &mut RegisterCommandsEvent<'_>) {
    let everyone = ["get", "unassigned", "report", "variety"];
    let operators = ["set <nutrient:word> <value:integer(0,100)>", "forget", "drain", "fill", "export"];
    event.commands.extend(everyone.map(|usage| Command::new(&format!("{ID} {usage}"))));
    event.commands.extend(operators.map(|usage| Command::op(&format!("{ID} {usage}"), OPERATOR)));
}

pub fn run(host: &mut dyn ServerHost, event: &RunModCommandEvent<'_>) -> Flow {
    let [root, action] = event.command.literals.as_slice() else {
        return Flow::Continue;
    };
    if root != ID {
        return Flow::Continue;
    }
    let done = match action.as_str() {
        "unassigned" => unassigned(host),
        "report" => report(host),
        "export" => export(host),
        _ => match event.command.player() {
            Some(player) => of_player(host, player, action, event.command),
            None => Err("This command needs a player.".into()),
        },
    };
    if let Err(why) = done {
        let _ = host.commands().failure(Text::literal(why));
    }
    Flow::Cancel
}

fn reply(host: &mut dyn ServerHost, line: impl Into<String>) {
    let _ = host.commands().feedback(Text::literal(line));
}

fn of_player(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    action: &str,
    command: &CommandInvocation,
) -> Result<(), String> {
    let mut change = |change: &dyn Fn(&mut Nutrition)| {
        server::change(host, player, change).ok_or("Your nutrition could not be read.")
    };
    match action {
        "get" => {
            let nutrition = change(&|_| {})?;
            for (n, nutrient) in ALL.iter().enumerate() {
                let status = Status::of(n, nutrition.levels[n], None).name();
                let line = format!(": {} / 100 ({status})", nutrition.shown(n));
                let line = text::say(&nutrient.label()).append(Text::literal(line));
                let _ = host.commands().feedback(line);
            }
        }
        "set" => {
            let (name, value) = match (command.argument("nutrient"), command.argument("value")) {
                (Some(CommandArgumentValue::String(name)), Some(CommandArgumentValue::Integer(value))) => {
                    (name.to_lowercase(), *value)
                }
                _ => return Err("Which nutrient, and what value?".into()),
            };
            let all = name == "all";
            let which = by_name(&name);
            if which.is_none() && !all {
                return Err(format!("No such nutrient: {name}"));
            }
            change(&|nutrition| {
                let chosen = |n: &usize| all || which == Some(*n);
                (0..COUNT).filter(chosen).for_each(|n| nutrition.levels[n] = value as f32);
            })?;
            reply(host, format!("{name} = {value}"));
        }
        "fill" | "drain" => {
            let value = if action == "fill" { 100.0 } else { 0.0 };
            change(&|nutrition| nutrition.levels = [value; COUNT])?;
            reply(host, format!("every nutrient = {value}"));
        }
        "forget" => {
            change(&|nutrition| nutrition.meals.clear())?;
            reply(host, "meal history cleared");
        }
        "variety" => {
            let meals = change(&|_| {})?.meals;
            let variety = settings::variety();
            let recent = &meals[meals.len().saturating_sub(variety.window.max(1) as usize)..];
            let different: std::collections::HashSet<_> = recent.iter().collect();
            let line = format!("last {} meal(s), {} different: ", recent.len(), different.len());
            reply(host, line + &recent.join(", "));
            if let Some(held) = held(host, player) {
                let worth = (variety.multiplier(&meals, &held) * 100.0).round();
                reply(host, format!("held food would be worth {worth}%"));
            }
        }
        _ => return Err("Unknown command.".into()),
    }
    Ok(())
}

/// The food in the player's main hand.
fn held(host: &dyn Host, player: PlayerRef) -> Option<String> {
    let stack = mod_api::LivingRef::new(player.entity()).hand_item(host, mod_api::Hand::Main)?;
    let id = stack.item().id(host);
    server::table(|table| table.item(table.index(&id)?).edible().then_some(id))
}

fn unassigned(host: &mut dyn ServerHost) -> Result<(), String> {
    let empty = server::table(|table| {
        let foods: Vec<usize> = table.foods().collect();
        let empty = foods.into_iter().filter(|food| table.worth(*food).values == NOTHING);
        let empty: Vec<usize> = empty.collect();
        empty.iter().map(|food| table.item(*food).id.clone()).collect::<Vec<_>>()
    });
    if empty.is_empty() {
        reply(host, "Every food resolves to at least one nutrient.");
        return Ok(());
    }
    reply(host, format!("{} food item(s) resolve to no nutrients:", empty.len()));
    empty.iter().for_each(|id| reply(host, format!("  {id}")));
    Ok(())
}

fn report(host: &mut dyn ServerHost) -> Result<(), String> {
    let (explicit, known) = server::table(|table| (table.explicit_len(), table.known_len()));
    reply(host, format!("explicit entries: {explicit}, resolved: {known}"));
    Ok(())
}

/// The table as the Java edition's export writes it.
fn export(host: &mut dyn ServerHost) -> Result<(), String> {
    let rows = server::table(|table| {
        let foods: Vec<usize> = table.foods().collect();
        let mut rows: Vec<String> = foods.iter().map(|food| row(table, *food)).collect();
        rows.sort();
        rows
    });
    let names = ALL.each_ref().map(|nutrient| nutrient.name).join(",");
    let file = format!("item,nutrition,saturation,{names},source,derived_from\n{}\n", rows.join("\n"));
    let path = mod_api::ConfigPath::new("foods.csv").map_err(|why| format!("{why:?}"))?;
    host.data_files()
        .write(&path, file.as_bytes())
        .map_err(|why| format!("Could not write the export: {why:?}"))?;
    reply(host, format!("Wrote {} foods to horizon-mod-data/{ID}/foods.csv", rows.len()));
    Ok(())
}

fn row(table: &mut crate::table::Table, food: usize) -> String {
    let worth = table.worth(food);
    let item = table.item(food);
    let (nutrition, saturation) = item.food.unwrap_or_default();
    let values = worth.values.map(|value| value.to_string()).join(",");
    let from = worth.from.iter().map(|from| table.item(*from).id.as_str()).collect::<Vec<_>>();
    let (id, source, from) = (&item.id, worth.source.name(), from.join(" "));
    format!("{id},{nutrition},{saturation:?},{values},{source},{from}")
}
