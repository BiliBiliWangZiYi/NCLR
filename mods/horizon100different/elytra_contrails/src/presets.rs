// SPDX-License-Identifier: MPL-2.0
// Generated from the original's config_presets and internal_presets JSON files (Elytra Contrails by dbrighthd).

//! The built-in presets, value for value the original's files.

use crate::config::Preset;

/// The presets of the original's Presets tab, in its order (by file name).
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "actionsandstuff",
        label: "Actions and Stuff",
        values: &[("enableTrail", "true"), ("glowingTrails", "false"), ("translucentTrails", "true"), ("wireframeTrails", "false"), ("enableRandomWidth", "false"), ("speedDependentTrail", "false"), ("fadeFirstPersonTrail", "true"), ("trailMovesWithElytraAngle", "true"), ("maxWidth", "0.07"), ("firstPersonFadeTime", "0.2"), ("trailLifetime", "0.6"), ("maxSamplePerSecond", "60"), ("trailMinSpeed", "0.75"), ("startRampDistance", "0.0"), ("endRampDistance", "10.0"), ("color", "#99FFFFFF"), ("prideTrail", ""), ("randomWidthVariation", "1.0"), ("fadeStart", "true"), ("fadeStartDistance", "5.0"), ("lifeTimeFade", "false"), ("prideTrailRight", ""), ("increaseWidthOverTime", "false"), ("startingWidthMultiplier", "1.0"), ("endingWidthMultiplier", "10.0"), ("distanceTillTrailStart", "0.0"), ("endDistanceFade", "false"), ("endDistanceFadeAmount", "1.0"), ("speedBasedAlpha", "false"), ("minAlphaSpeed", "0.75"), ("maxAlphaSpeed", "2.0"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("trailMovesWithAngleOfAttack", "false"), ("useColorBoth", "true"), ("colorRight", "#FFFFFFFF"), ("wingtipVerticalPosition", "0.5"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "1.0"), ("distanceTillTrailEnd", "0.0"), ("aoaBasedAlpha", "false"), ("minAlphaAOA", "10.0"), ("maxAlphaAOA", "90.0"), ("aoaBasedWidth", "false"), ("minWidthAOA", "10.0"), ("maxWidthAOA", "90.0"), ("edgeFade", "false")],
    },
    Preset {
        name: "cape_aurora_or_pancape",
        label: "Cape: Aurora / Pan",
        values: &[("trailMovesWithAngleOfAttack", "false"), ("trailMovesWithElytraAngle", "false"), ("wingtipVerticalPosition", "1"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "0.67")],
    },
    Preset {
        name: "cape_fifteen_year",
        label: "Cape: Fifteen Year",
        values: &[("trailMovesWithAngleOfAttack", "false"), ("trailMovesWithElytraAngle", "true"), ("wingtipVerticalPosition", "1"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "1.0")],
    },
    Preset {
        name: "cape_midnight_trail",
        label: "Cape: Midnight Trail",
        values: &[("trailMovesWithAngleOfAttack", "false"), ("trailMovesWithElytraAngle", "false"), ("wingtipVerticalPosition", "1"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "0.333")],
    },
    Preset {
        name: "cape_twisted",
        label: "Cape: Twisted",
        values: &[("trailMovesWithAngleOfAttack", "true"), ("trailMovesWithElytraAngle", "false"), ("wingtipVerticalPosition", "0.5"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "0.67")],
    },
    Preset {
        name: "default",
        label: "Default",
        values: &[("enableTrail", "true"), ("enableRandomWidth", "false"), ("speedDependentTrail", "true"), ("trailMinSpeed", "0.8"), ("trailMovesWithElytraAngle", "true"), ("maxWidth", "0.05"), ("trailLifetime", "2.5"), ("startRampDistance", "4.0"), ("endRampDistance", "10.0"), ("color", "-1"), ("randomWidthVariation", "0.5"), ("prideTrail", ""), ("fadeStart", "false"), ("fadeStartDistance", "1.0"), ("lifeTimeFade", "true"), ("glowingTrails", "false"), ("translucentTrails", "true"), ("wireframeTrails", "false"), ("alwaysShowTrailDuringTwirl", "false"), ("prideTrailRight", ""), ("increaseWidthOverTime", "false"), ("startingWidthMultiplier", "1.0"), ("endingWidthMultiplier", "5.0"), ("distanceTillTrailStart", "0.0"), ("endDistanceFade", "false"), ("endDistanceFadeAmount", "1.0"), ("speedBasedAlpha", "false"), ("minAlphaSpeed", "0.75"), ("maxAlphaSpeed", "2.0"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("trailMovesWithAngleOfAttack", "true"), ("useColorBoth", "true"), ("colorRight", "-1"), ("wingtipVerticalPosition", "0.5"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "1.0"), ("distanceTillTrailEnd", "0.0"), ("aoaBasedAlpha", "false"), ("minAlphaAOA", "10.0"), ("maxAlphaAOA", "90.0"), ("aoaBasedWidth", "false"), ("minWidthAOA", "10.0"), ("maxWidthAOA", "90.0"), ("edgeFade", "false")],
    },
    Preset {
        name: "green",
        label: "Green",
        values: &[("enableTrail", "true"), ("glowingTrails", "true"), ("translucentTrails", "false"), ("wireframeTrails", "false"), ("enableRandomWidth", "false"), ("speedDependentTrail", "true"), ("fadeFirstPersonTrail", "true"), ("trailMovesWithElytraAngle", "true"), ("maxWidth", "0.1"), ("firstPersonFadeTime", "0.2"), ("trailLifetime", "2.5"), ("maxSamplePerSecond", "60"), ("trailMinSpeed", "0.75"), ("startRampDistance", "4.0"), ("endRampDistance", "10.0"), ("color", "#FF29E078"), ("prideTrail", ""), ("randomWidthVariation", "1.0"), ("fadeStart", "false"), ("fadeStartDistance", "4.0"), ("lifeTimeFade", "true"), ("prideTrailRight", ""), ("increaseWidthOverTime", "false"), ("startingWidthMultiplier", "1.0"), ("endingWidthMultiplier", "10.0"), ("distanceTillTrailStart", "0.0"), ("endDistanceFade", "false"), ("endDistanceFadeAmount", "1.0"), ("speedBasedAlpha", "false"), ("minAlphaSpeed", "0.75"), ("maxAlphaSpeed", "2.0"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("useColorBoth", "true"), ("trailMovesWithAngleOfAttack", "true"), ("colorRight", "#FFFFFFFF"), ("wingtipVerticalPosition", "0.5"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "1.0"), ("distanceTillTrailEnd", "0.0"), ("aoaBasedAlpha", "false"), ("minAlphaAOA", "10.0"), ("maxAlphaAOA", "90.0"), ("aoaBasedWidth", "false"), ("minWidthAOA", "10.0"), ("maxWidthAOA", "90.0"), ("edgeFade", "false")],
    },
    Preset {
        name: "hackerman",
        label: "Hackerman",
        values: &[("enableTrail", "true"), ("glowingTrails", "true"), ("translucentTrails", "false"), ("wireframeTrails", "true"), ("enableRandomWidth", "false"), ("speedDependentTrail", "true"), ("fadeFirstPersonTrail", "true"), ("trailMovesWithElytraAngle", "true"), ("maxWidth", "0.5"), ("firstPersonFadeTime", "0.2"), ("trailLifetime", "2.5"), ("maxSamplePerSecond", "60"), ("trailMinSpeed", "0.75"), ("startRampDistance", "4.0"), ("endRampDistance", "10.0"), ("color", "#FF00FF00"), ("prideTrail", ""), ("randomWidthVariation", "1.0"), ("fadeStart", "false"), ("fadeStartDistance", "4.0"), ("lifeTimeFade", "false"), ("prideTrailRight", ""), ("increaseWidthOverTime", "false"), ("startingWidthMultiplier", "0.0"), ("endingWidthMultiplier", "10.0"), ("distanceTillTrailStart", "0.0"), ("endDistanceFade", "false"), ("endDistanceFadeAmount", "1.0"), ("speedBasedAlpha", "false"), ("minAlphaSpeed", "0.75"), ("maxAlphaSpeed", "2.0"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("trailMovesWithAngleOfAttack", "true"), ("useColorBoth", "true"), ("colorRight", "#FFFFFFFF"), ("wingtipVerticalPosition", "0.5"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "1.0"), ("distanceTillTrailEnd", "0.0"), ("aoaBasedAlpha", "false"), ("minAlphaAOA", "10.0"), ("maxAlphaAOA", "90.0"), ("aoaBasedWidth", "false"), ("minWidthAOA", "10.0"), ("maxWidthAOA", "90.0"), ("edgeFade", "false")],
    },
    Preset {
        name: "hide",
        label: "Hide",
        values: &[("enableTrail", "true"), ("glowingTrails", "true"), ("translucentTrails", "false"), ("wireframeTrails", "false"), ("enableRandomWidth", "false"), ("speedDependentTrail", "true"), ("fadeFirstPersonTrail", "true"), ("trailMovesWithElytraAngle", "true"), ("maxWidth", "1.0"), ("firstPersonFadeTime", "0.2"), ("trailLifetime", "2.5"), ("maxSamplePerSecond", "60"), ("trailMinSpeed", "0.75"), ("startRampDistance", "4.0"), ("endRampDistance", "10.0"), ("color", "#FFFFFFFF"), ("prideTrail", "hide"), ("randomWidthVariation", "1.0"), ("fadeStart", "false"), ("fadeStartDistance", "4.0"), ("lifeTimeFade", "false"), ("prideTrailRight", "hide_two"), ("increaseWidthOverTime", "false"), ("startingWidthMultiplier", "1.0"), ("endingWidthMultiplier", "10.0"), ("distanceTillTrailStart", "0.0"), ("endDistanceFade", "false"), ("endDistanceFadeAmount", "1.0"), ("speedBasedAlpha", "false"), ("minAlphaSpeed", "0.75"), ("maxAlphaSpeed", "2.0"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("trailMovesWithAngleOfAttack", "true"), ("useColorBoth", "true"), ("colorRight", "#FFFFFFFF"), ("wingtipVerticalPosition", "0.5"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "1.0"), ("distanceTillTrailEnd", "0.0"), ("aoaBasedAlpha", "false"), ("minAlphaAOA", "10.0"), ("maxAlphaAOA", "90.0"), ("aoaBasedWidth", "false"), ("minWidthAOA", "10.0"), ("maxWidthAOA", "90.0"), ("edgeFade", "false")],
    },
    Preset {
        name: "jet_engine",
        label: "Jet Engine",
        values: &[("enableTrail", "true"), ("glowingTrails", "false"), ("translucentTrails", "true"), ("wireframeTrails", "false"), ("enableRandomWidth", "true"), ("speedDependentTrail", "false"), ("fadeFirstPersonTrail", "true"), ("trailMovesWithElytraAngle", "true"), ("maxWidth", "0.07"), ("firstPersonFadeTime", "0.2"), ("trailLifetime", "2.5"), ("trailMinSpeed", "0.75"), ("startRampDistance", "0.0"), ("endRampDistance", "0.0"), ("color", "-1711276033"), ("prideTrail", ""), ("randomWidthVariation", "1.0"), ("fadeStart", "true"), ("fadeStartDistance", "5.0"), ("lifeTimeFade", "true"), ("prideTrailRight", ""), ("increaseWidthOverTime", "true"), ("startingWidthMultiplier", "1.0"), ("endingWidthMultiplier", "20.0"), ("distanceTillTrailStart", "2.0"), ("endDistanceFade", "true"), ("endDistanceFadeAmount", "1.0"), ("speedBasedAlpha", "true"), ("minAlphaSpeed", "0"), ("maxAlphaSpeed", "0.7"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("trailMovesWithAngleOfAttack", "false"), ("useColorBoth", "true"), ("colorRight", "#FFFFFFFF"), ("wingtipVerticalPosition", "0.5"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "1.0"), ("distanceTillTrailEnd", "0.0"), ("aoaBasedAlpha", "false"), ("minAlphaAOA", "10.0"), ("maxAlphaAOA", "90.0"), ("aoaBasedWidth", "false"), ("minWidthAOA", "10.0"), ("maxWidthAOA", "90.0"), ("edgeFade", "false")],
    },
    Preset {
        name: "rainbow",
        label: "Rainbow",
        values: &[("enableTrail", "true"), ("glowingTrails", "true"), ("translucentTrails", "false"), ("wireframeTrails", "false"), ("enableRandomWidth", "false"), ("speedDependentTrail", "true"), ("fadeFirstPersonTrail", "true"), ("trailMovesWithElytraAngle", "true"), ("maxWidth", "0.25"), ("firstPersonFadeTime", "0.2"), ("trailLifetime", "2.5"), ("maxSamplePerSecond", "60"), ("trailMinSpeed", "0.75"), ("startRampDistance", "4.0"), ("endRampDistance", "10.0"), ("color", "#FFFFFFFF"), ("prideTrail", "rainbow"), ("randomWidthVariation", "1.0"), ("fadeStart", "false"), ("fadeStartDistance", "4.0"), ("lifeTimeFade", "false"), ("prideTrailRight", ""), ("increaseWidthOverTime", "false"), ("startingWidthMultiplier", "0.0"), ("endingWidthMultiplier", "1.0"), ("distanceTillTrailStart", "0.0"), ("endDistanceFade", "false"), ("endDistanceFadeAmount", "1.0"), ("speedBasedAlpha", "false"), ("minAlphaSpeed", "0.75"), ("maxAlphaSpeed", "2.0"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("trailMovesWithAngleOfAttack", "true"), ("useColorBoth", "true"), ("colorRight", "#FFFFFFFF"), ("wingtipVerticalPosition", "0.5"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "1.0"), ("distanceTillTrailEnd", "0.0"), ("aoaBasedAlpha", "false"), ("minAlphaAOA", "10.0"), ("maxAlphaAOA", "90.0"), ("aoaBasedWidth", "false"), ("minWidthAOA", "10.0"), ("maxWidthAOA", "90.0"), ("edgeFade", "false")],
    },
    Preset {
        name: "subtle",
        label: "Subtle",
        values: &[("enableTrail", "true"), ("enableRandomWidth", "false"), ("speedDependentTrail", "true"), ("trailMinSpeed", "0.8"), ("trailMovesWithElytraAngle", "true"), ("maxWidth", "0.075"), ("trailLifetime", "2.5"), ("startRampDistance", "4.0"), ("endRampDistance", "10.0"), ("color", "-923865362"), ("randomWidthVariation", "0.5"), ("prideTrail", ""), ("fadeStart", "false"), ("fadeStartDistance", "1.0"), ("lifeTimeFade", "true"), ("glowingTrails", "false"), ("translucentTrails", "true"), ("wireframeTrails", "false"), ("alwaysShowTrailDuringTwirl", "false"), ("prideTrailRight", ""), ("increaseWidthOverTime", "false"), ("startingWidthMultiplier", "1.0"), ("endingWidthMultiplier", "5.0"), ("distanceTillTrailStart", "0.0"), ("endDistanceFade", "false"), ("endDistanceFadeAmount", "1.0"), ("speedBasedAlpha", "false"), ("minAlphaSpeed", "0.75"), ("maxAlphaSpeed", "2.0"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("trailMovesWithAngleOfAttack", "true"), ("useColorBoth", "true"), ("colorRight", "-1"), ("wingtipVerticalPosition", "0.5"), ("wingtipHorizontalPosition", "1.0"), ("wingtipDepthPosition", "1.0"), ("distanceTillTrailEnd", "0.0"), ("aoaBasedAlpha", "true"), ("minAlphaAOA", "10.0"), ("maxAlphaAOA", "110.0"), ("aoaBasedWidth", "false"), ("minWidthAOA", "10.0"), ("maxWidthAOA", "90.0"), ("edgeFade", "true")],
    },
];

/// The built-in entity packs' presets (`internal:arrow`, …).
pub const ENTITY_PRESETS: &[Preset] = &[
    Preset {
        name: "allay",
        label: "allay",
        values: &[("enableTrail", "true"), ("enableRandomWidth", "false"), ("speedDependentTrail", "false"), ("trailMinSpeed", "0.75"), ("trailMovesWithElytraAngle", "true"), ("maxWidth", "0.2"), ("trailLifetime", "1.0"), ("startRampDistance", "0.0"), ("endRampDistance", "3.0"), ("color", "-16711681"), ("randomWidthVariation", "0.5"), ("prideTrail", ""), ("fadeStart", "false"), ("fadeStartDistance", "1.0"), ("lifeTimeFade", "true"), ("glowingTrails", "true"), ("translucentTrails", "true"), ("wireframeTrails", "false"), ("alwaysShowTrailDuringTwirl", "false"), ("prideTrailRight", ""), ("increaseWidthOverTime", "false"), ("startingWidthMultiplier", "1.0"), ("endingWidthMultiplier", "5.0"), ("distanceTillTrailStart", "0.0"), ("endDistanceFade", "false"), ("endDistanceFadeAmount", "1.0"), ("speedBasedAlpha", "false"), ("minAlphaSpeed", "0.75"), ("maxAlphaSpeed", "2.0"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("trailMovesWithAngleOfAttack", "true"), ("useColorBoth", "true"), ("colorRight", "-1"), ("wingtipVerticalPosition", "0.5"), ("wingtipHorizontalPosition", "1.0")],
    },
    Preset {
        name: "arrow",
        label: "arrow",
        values: &[("enableTrail", "true"), ("glowingTrails", "false"), ("translucentTrails", "true"), ("wireframeTrails", "false"), ("enableRandomWidth", "false"), ("speedDependentTrail", "true"), ("fadeFirstPersonTrail", "true"), ("maxWidth", "0.1"), ("firstPersonFadeTime", "0.3"), ("trailLifetime", "0.5"), ("maxSamplePerSecond", "60"), ("trailMinSpeed", "0.05"), ("startRampDistance", "4.0"), ("endRampDistance", "10.0"), ("color", "#FFAAAAAA"), ("prideTrail", ""), ("randomWidthVariation", "1.0"), ("fadeStart", "false"), ("fadeStartDistance", "4.0"), ("lifeTimeFade", "false"), ("endDistanceFade", "true"), ("endDistanceFadeAmount", "1"), ("speedBasedAlpha", "false"), ("minAlphaSpeed", "0.75"), ("maxAlphaSpeed", "2.0"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("trailMovesWithAngleOfAttack", "true"), ("useColorBoth", "true"), ("colorRight", "-1"), ("distanceTillTrailEnd", "0.0")],
    },
    Preset {
        name: "spectral_arrow",
        label: "spectral_arrow",
        values: &[("enableTrail", "true"), ("glowingTrails", "true"), ("translucentTrails", "false"), ("wireframeTrails", "false"), ("enableRandomWidth", "false"), ("speedDependentTrail", "true"), ("fadeFirstPersonTrail", "true"), ("maxWidth", "0.1"), ("firstPersonFadeTime", "0.3"), ("trailLifetime", "0.5"), ("maxSamplePerSecond", "60"), ("trailMinSpeed", "0.05"), ("startRampDistance", "4.0"), ("endRampDistance", "10.0"), ("color", "#AAFFFF77"), ("prideTrail", ""), ("randomWidthVariation", "1.0"), ("fadeStart", "false"), ("fadeStartDistance", "4.0"), ("lifeTimeFade`", "false"), ("endDistanceFade", "true"), ("endDistanceFadeAmount", "1"), ("speedBasedAlpha", "false"), ("minAlphaSpeed", "0.75"), ("maxAlphaSpeed", "2.0"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("trailMovesWithAngleOfAttack", "true"), ("useColorBoth", "true"), ("colorRight", "-1"), ("distanceTillTrailEnd", "0.0")],
    },
    Preset {
        name: "exp",
        label: "exp",
        values: &[("enableTrail", "true"), ("enableRandomWidth", "false"), ("speedDependentTrail", "true"), ("trailMinSpeed", "0.02"), ("trailMovesWithElytraAngle", "true"), ("maxWidth", "0.1"), ("trailLifetime", "1.0"), ("startRampDistance", "0.0"), ("endRampDistance", "3.0"), ("color", "-16711681"), ("randomWidthVariation", "0.5"), ("prideTrail", ""), ("fadeStart", "true"), ("fadeStartDistance", "0.1"), ("fadeEnd", "true"), ("glowingTrails", "true"), ("translucentTrails", "true"), ("wireframeTrails", "false"), ("alwaysShowTrailDuringTwirl", "false"), ("prideTrailRight", ""), ("increaseWidthOverTime", "false"), ("startingWidthMultiplier", "1.0"), ("endingWidthMultiplier", "5.0"), ("distanceTillTrailStart", "0.0"), ("endDistanceFade", "false"), ("endDistanceFadeAmount", "1.0"), ("speedBasedAlpha", "false"), ("minAlphaSpeed", "0.75"), ("maxAlphaSpeed", "2.0"), ("speedBasedWidth", "false"), ("minWidthSpeed", "0.75"), ("maxWidthSpeed", "2.0"), ("trailMovesWithAngleOfAttack", "true"), ("useColorBoth", "true"), ("colorRight", "-1"), ("wingtipVerticalPosition", "0.5"), ("wingtipHorizontalPosition", "1.0")],
    },
];
