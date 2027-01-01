// Écrit par `outils/contenu.py` (`SOURCES_E`) : ne pas modifier à la main.
use super::reserves::{Sale, Seche, Source};

/// Ce que le tonneau sale et le séchoir sèche, et la faim que garde leur produit.
pub const SOURCES: &[Source] = &[
    Source { id: "minecraft:beef", sale: Some(Sale::Viande), seche: Some(Seche::Viande), faim: 8, saturation: 12.8 },
    Source { id: "minecraft:porkchop", sale: Some(Sale::Viande), seche: Some(Seche::Viande), faim: 8, saturation: 12.8 },
    Source { id: "minecraft:mutton", sale: Some(Sale::Viande), seche: Some(Seche::Viande), faim: 6, saturation: 9.6 },
    Source { id: "minecraft:chicken", sale: Some(Sale::Viande), seche: None, faim: 6, saturation: 7.2 },
    Source { id: "minecraft:rabbit", sale: Some(Sale::Viande), seche: Some(Seche::Viande), faim: 5, saturation: 6.0 },
    Source { id: "minecraft:cod", sale: Some(Sale::Poisson), seche: None, faim: 5, saturation: 6.0 },
    Source { id: "minecraft:salmon", sale: Some(Sale::Poisson), seche: None, faim: 6, saturation: 9.6 },
    Source { id: "minecraft:apple", sale: None, seche: Some(Seche::Fruit), faim: 5, saturation: 3.0 },
    Source { id: "minecraft:sweet_berries", sale: None, seche: Some(Seche::Fruit), faim: 3, saturation: 1.0 },
    Source { id: "minecraft:glow_berries", sale: None, seche: Some(Seche::Fruit), faim: 3, saturation: 1.0 },
    Source { id: "minecraft:melon_slice", sale: None, seche: Some(Seche::Fruit), faim: 3, saturation: 1.8 },
];
