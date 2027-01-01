// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Tabs, collapsible groups, and option definitions matching Better Clouds 1.15.2
//! (`ConfigGUI.java` and `ShaderPresetGUI.java`).

use crate::core::settings::{CloudConfig, TimeSource};
use crate::ui::format::{
    WORLD_CURVATURE_VALUES, format_blocks_per_second, format_degrees, format_number,
    format_percent, format_times, format_two_decimals, snap_f32, snap_i32,
};

/// Default vanilla cloud distance in chunks (`options.renderCloudsDistance`).
pub const DEFAULT_CLOUD_DISTANCE: i32 = 128;
/// Minimum allowed cloud distance in chunks (owner requirement: `2..128`).
pub const MIN_CLOUD_DISTANCE: i32 = 2;
/// Maximum allowed cloud distance in chunks.
pub const MAX_CLOUD_DISTANCE: i32 = 128;

/// All 7 category tabs in Better Clouds 1.15.2's exact order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TabId {
    Common,
    Generation,
    Appearance,
    Performance,
    Shaders,
    Noise,
    Compat,
}

impl TabId {
    pub const ALL: &'static [TabId] = &[
        TabId::Common,
        TabId::Generation,
        TabId::Appearance,
        TabId::Performance,
        TabId::Shaders,
        TabId::Noise,
        TabId::Compat,
    ];

    pub const fn lang_key(self) -> &'static str {
        match self {
            TabId::Common => "betterclouds.config.category.common",
            TabId::Generation => "betterclouds.config.category.generation",
            TabId::Appearance => "betterclouds.config.category.appearance",
            TabId::Performance => "betterclouds.config.category.performance",
            TabId::Shaders => "betterclouds.config.category.shaders",
            TabId::Noise => "betterclouds.config.category.noise",
            TabId::Compat => "betterclouds.config.category.compat",
        }
    }

    pub const fn fallback_label(self) -> &'static str {
        match self {
            TabId::Common => "Common",
            TabId::Generation => "Generation",
            TabId::Appearance => "Appearance",
            TabId::Performance => "Performance",
            TabId::Shaders => "Shaders",
            TabId::Noise => "Noise",
            TabId::Compat => "Mod Interop",
        }
    }
}

/// Formatting mode for a numeric slider's readout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderFormat {
    Percent,
    Times,
    BlocksPerSecond,
    Degrees,
    TwoDecimals,
    Number,
}

/// Identifiers for all config options shared across tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OptionId {
    // Common / Visibility
    Enabled,
    Opacity,
    OpacityFactor,
    OpacityExponent,
    // Geometry & Generation
    SizeXz,
    SizeY,
    Spacing,
    SamplingScale,
    CloudDistance,
    RandomPlacement,
    Fuzziness,
    Sparsity,
    BottomSparsity,
    YRange,
    YOffset,
    TimeSource,
    ChunkSize,
    ScaleFalloffMin,
    TravelSpeed,
    WindEffectFactor,
    WindSpeedFactor,
    // Fog
    FogRangeFactor,
    FogDensityFactor,
    FogEndFactor,
    // Color
    ColorVariationFactor,
    Gamma,
    DayBrightness,
    NightBrightness,
    Saturation,
    TopColor,
    BottomColor,
    ColorTransitionEnd,
    // Sky
    NearCloudFade,
    CelestialBodyHalo,
    SunHaloSizeMultiplier,
    MoonHaloSizeMultiplier,
    // Performance Technical
    UsePersistentBuffers,
    UseFrustumCulling,
    UseSamplerCaching,
    // Shaders Misc & Technical
    WorldCurvatureSize,
    SunPathAngle,
    SunriseStartTime,
    SunriseEndTime,
    SunsetStartTime,
    SunsetEndTime,
    UpscaleResolutionFactor,
}

/// Control type rendered on the right half of an option row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ControlSpec {
    /// Custom ON/OFF toggle using dedicated translation keys (e.g. `enabled.true` / `.false`).
    CustomToggle {
        on_key: &'static str,
        on_fallback: &'static str,
        off_key: &'static str,
        off_fallback: &'static str,
    },
    /// Tick-box boolean control (`TickBoxController`).
    Checkbox,
    /// Cycling enum control (`TimeSource`).
    TimeSourceEnum,
    /// Continuous/stepped float slider.
    FloatSlider {
        min: f32,
        max: f32,
        step: f32,
        format: SliderFormat,
    },
    /// Stepped integer slider.
    IntSlider {
        min: i32,
        max: i32,
        step: i32,
    },
    /// Discrete 15-value slider over `WORLD_CURVATURE_VALUES` (`0` shown as `options.off`).
    WorldCurvatureSlider,
    /// Bounded integer text field (`sunriseStartTime`, `sunsetEndTime`, ...).
    IntField {
        min: i32,
        max: i32,
    },
    /// Real HSV + `#RRGGBB` hex color picker control (`topColor`, `bottomColor`).
    Color,
}

/// Metadata for one option row.
#[derive(Clone, Copy, Debug)]
pub struct OptionDef {
    pub id: OptionId,
    pub label_key: &'static str,
    pub label_fallback: &'static str,
    pub desc_key: Option<&'static str>,
    pub desc_fallback: &'static str,
    pub control: ControlSpec,
    /// True when this option lives inside the active shader preset (read-only on non-editable presets).
    pub shader_preset_field: bool,
}

/// One collapsible group on a tab.
#[derive(Clone, Copy, Debug)]
pub struct GroupDef {
    pub id: &'static str,
    pub label_key: &'static str,
    pub label_fallback: &'static str,
    pub desc_key: Option<&'static str>,
    pub options: &'static [OptionId],
}

/// Returns the static definition of `id`.
pub fn option_def(id: OptionId) -> OptionDef {
    match id {
        OptionId::Enabled => OptionDef {
            id,
            label_key: "betterclouds.config.entry.enabled",
            label_fallback: "Enabled",
            desc_key: Some("betterclouds.config.entry.enabled.description"),
            desc_fallback: "Enable/Disable Better Clouds",
            control: ControlSpec::CustomToggle {
                on_key: "betterclouds.config.entry.enabled.true",
                on_fallback: "§cB§6e§et§at§3e§9r §cC§6l§eo§au§3d§9s§r",
                off_key: "betterclouds.config.entry.enabled.false",
                off_fallback: "§4Vanilla§r",
            },
            shader_preset_field: false,
        },
        OptionId::Opacity => OptionDef {
            id,
            label_key: "betterclouds.config.entry.opacity",
            label_fallback: "Opacity",
            desc_key: Some("betterclouds.config.entry.opacity.description"),
            desc_fallback: "The opacity of an individual cloud cube",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 1.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: true,
        },
        OptionId::OpacityFactor => OptionDef {
            id,
            label_key: "betterclouds.config.entry.opacityFactor",
            label_fallback: "Opacity Factor",
            desc_key: Some("betterclouds.config.entry.opacityFactor.description"),
            desc_fallback: "The final opacity is scaled by this factor",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 1.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: true,
        },
        OptionId::OpacityExponent => OptionDef {
            id,
            label_key: "betterclouds.config.entry.opacityExponent",
            label_fallback: "Opacity Exponent",
            desc_key: Some("betterclouds.config.entry.opacityExponent.description"),
            desc_fallback: "Affects how quickly the maximum opacity is reached",
            control: ControlSpec::FloatSlider {
                min: 0.25,
                max: 4.0,
                step: 0.01,
                format: SliderFormat::TwoDecimals,
            },
            shader_preset_field: true,
        },
        OptionId::SizeXz => OptionDef {
            id,
            label_key: "betterclouds.config.entry.sizeXZ",
            label_fallback: "Width",
            desc_key: Some("betterclouds.config.entry.sizeXZ.description"),
            desc_fallback: "The width of an individual cloud cube",
            control: ControlSpec::FloatSlider {
                min: 2.0,
                max: 64.0,
                step: 1.0,
                format: SliderFormat::Number,
            },
            shader_preset_field: false,
        },
        OptionId::SizeY => OptionDef {
            id,
            label_key: "betterclouds.config.entry.sizeY",
            label_fallback: "Height",
            desc_key: Some("betterclouds.config.entry.sizeY.description"),
            desc_fallback: "The height of an individual cloud cube",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 32.0,
                step: 1.0,
                format: SliderFormat::Number,
            },
            shader_preset_field: false,
        },
        OptionId::Spacing => OptionDef {
            id,
            label_key: "betterclouds.config.entry.spacing",
            label_fallback: "Spacing",
            desc_key: Some("betterclouds.config.entry.spacing.description"),
            desc_fallback: "Horizontal distance between individual cloud cubes",
            control: ControlSpec::FloatSlider {
                min: 2.0,
                max: 64.0,
                step: 0.25,
                format: SliderFormat::Number,
            },
            shader_preset_field: false,
        },
        OptionId::SamplingScale => OptionDef {
            id,
            label_key: "betterclouds.config.entry.samplingScale",
            label_fallback: "Sampling Scale",
            desc_key: Some("betterclouds.config.entry.samplingScale.description"),
            desc_fallback: "Affects the detail frequency",
            control: ControlSpec::FloatSlider {
                min: 0.25,
                max: 4.0,
                step: 0.01,
                format: SliderFormat::Times,
            },
            shader_preset_field: false,
        },
        OptionId::CloudDistance => OptionDef {
            id,
            label_key: "options.renderCloudsDistance",
            label_fallback: "Cloud Distance",
            desc_key: None,
            desc_fallback: "",
            control: ControlSpec::IntSlider {
                min: MIN_CLOUD_DISTANCE,
                max: MAX_CLOUD_DISTANCE,
                step: 1,
            },
            shader_preset_field: false,
        },
        OptionId::RandomPlacement => OptionDef {
            id,
            label_key: "betterclouds.config.entry.randomPlacement",
            label_fallback: "Random Placement",
            desc_key: Some("betterclouds.config.entry.randomPlacement.description"),
            desc_fallback: "Random offset to the individual cloud cubes",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 1.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: false,
        },
        OptionId::Fuzziness => OptionDef {
            id,
            label_key: "betterclouds.config.entry.fuzziness",
            label_fallback: "Fuzziness",
            desc_key: Some("betterclouds.config.entry.fuzziness.description"),
            desc_fallback: "How well defined the outline of clouds are",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 1.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: false,
        },
        OptionId::Sparsity => OptionDef {
            id,
            label_key: "betterclouds.config.entry.sparsity",
            label_fallback: "Sparsity",
            desc_key: Some("betterclouds.config.entry.sparsity.description"),
            desc_fallback: "Removes this percentage of individual cloud cubes",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 1.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: false,
        },
        OptionId::BottomSparsity => OptionDef {
            id,
            label_key: "betterclouds.config.entry.bottomSparsity",
            label_fallback: "Bottom sparsity",
            desc_key: Some("betterclouds.config.entry.bottomSparsity.description"),
            desc_fallback: "Percentage of cloud cubes that generate a second cube underneath",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 1.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: false,
        },
        OptionId::YRange => OptionDef {
            id,
            label_key: "betterclouds.config.entry.yRange",
            label_fallback: "Height Range",
            desc_key: Some("betterclouds.config.entry.yRange.description"),
            desc_fallback: "Vertical distance between individual cloud cubes",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 265.0,
                step: 1.0,
                format: SliderFormat::Number,
            },
            shader_preset_field: false,
        },
        OptionId::YOffset => OptionDef {
            id,
            label_key: "betterclouds.config.entry.yOffset",
            label_fallback: "Height Offset",
            desc_key: Some("betterclouds.config.entry.yOffset.description"),
            desc_fallback: "Adjusts the y level of the clouds",
            control: ControlSpec::FloatSlider {
                min: -384.0,
                max: 256.0,
                step: 8.0,
                format: SliderFormat::Number,
            },
            shader_preset_field: false,
        },
        OptionId::TimeSource => OptionDef {
            id,
            label_key: "betterclouds.config.entry.timeSource",
            label_fallback: "Time source",
            desc_key: Some("betterclouds.config.entry.timeSource.description"),
            desc_fallback: "Determines what time source the clouds use for generation",
            control: ControlSpec::TimeSourceEnum,
            shader_preset_field: false,
        },
        OptionId::ChunkSize => OptionDef {
            id,
            label_key: "betterclouds.config.entry.chunkSize",
            label_fallback: "Chunk Size",
            desc_key: Some("betterclouds.config.entry.chunkSize.description"),
            desc_fallback: "How many clouds are generated at once",
            control: ControlSpec::IntSlider {
                min: 16,
                max: 128,
                step: 8,
            },
            shader_preset_field: false,
        },
        OptionId::ScaleFalloffMin => OptionDef {
            id,
            label_key: "betterclouds.config.entry.scaleFalloffMin",
            label_fallback: "Scale Falloff",
            desc_key: Some("betterclouds.config.entry.scaleFalloffMin.description"),
            desc_fallback: "How big clouds appear at the edge of the view distance",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 1.0,
                step: 0.05,
                format: SliderFormat::Percent,
            },
            shader_preset_field: false,
        },
        OptionId::TravelSpeed => OptionDef {
            id,
            label_key: "betterclouds.config.entry.travelSpeed",
            label_fallback: "Travel Speed",
            desc_key: Some("betterclouds.config.entry.travelSpeed.description"),
            desc_fallback: "How fast the clouds travel across the sky",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 0.4,
                step: 0.005,
                format: SliderFormat::BlocksPerSecond,
            },
            shader_preset_field: false,
        },
        OptionId::WindEffectFactor => OptionDef {
            id,
            label_key: "betterclouds.config.entry.windEffectFactor",
            label_fallback: "Wind Effect",
            desc_key: Some("betterclouds.config.entry.windEffectFactor.description"),
            desc_fallback: "How much the size of individual cloud cubes changes dynamically",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 1.0,
                step: 0.05,
                format: SliderFormat::Percent,
            },
            shader_preset_field: false,
        },
        OptionId::WindSpeedFactor => OptionDef {
            id,
            label_key: "betterclouds.config.entry.windSpeedFactor",
            label_fallback: "Wind Speed",
            desc_key: Some("betterclouds.config.entry.windSpeedFactor.description"),
            desc_fallback: "How fast the size of individual cloud cubes changes dynamically",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 1.0,
                step: 0.05,
                format: SliderFormat::Percent,
            },
            shader_preset_field: false,
        },
        OptionId::FogRangeFactor => OptionDef {
            id,
            label_key: "betterclouds.config.entry.fogRangeFactor",
            label_fallback: "Fog Transition Factor",
            desc_key: Some("betterclouds.config.entry.fogRangeFactor.description"),
            desc_fallback: "Controls the fade-out range",
            control: ControlSpec::FloatSlider {
                min: 0.1,
                max: 8.0,
                step: 0.1,
                format: SliderFormat::Times,
            },
            shader_preset_field: false,
        },
        OptionId::FogDensityFactor => OptionDef {
            id,
            label_key: "betterclouds.config.entry.fogDensityFactor",
            label_fallback: "Fog Density Factor",
            desc_key: Some("betterclouds.config.entry.fogDensityFactor.description"),
            desc_fallback: "Controls fog density",
            control: ControlSpec::FloatSlider {
                min: 0.1,
                max: 8.0,
                step: 0.1,
                format: SliderFormat::Times,
            },
            shader_preset_field: false,
        },
        OptionId::FogEndFactor => OptionDef {
            id,
            label_key: "betterclouds.config.entry.fogEndFactor",
            label_fallback: "Fog Distance Factor",
            desc_key: Some("betterclouds.config.entry.fogEndFactor.description"),
            desc_fallback: "Controls the fade-out end distance",
            control: ControlSpec::FloatSlider {
                min: 0.1,
                max: 8.0,
                step: 0.1,
                format: SliderFormat::Times,
            },
            shader_preset_field: false,
        },
        OptionId::ColorVariationFactor => OptionDef {
            id,
            label_key: "betterclouds.config.entry.colorVariationFactor",
            label_fallback: "Color Variation Factor",
            desc_key: Some("betterclouds.config.entry.colorVariationFactor.description"),
            desc_fallback: "How much the color of individual cloud cubes changes dynamically",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 1.0,
                step: 0.05,
                format: SliderFormat::Percent,
            },
            shader_preset_field: false,
        },
        OptionId::Gamma => OptionDef {
            id,
            label_key: "betterclouds.config.entry.gamma",
            label_fallback: "Gamma",
            desc_key: Some("betterclouds.config.entry.gamma.description"),
            desc_fallback: "Affects the brightness and contrast\nNegative values represent 1/γ",
            control: ControlSpec::FloatSlider {
                min: -5.0,
                max: 5.0,
                step: 0.01,
                format: SliderFormat::TwoDecimals,
            },
            shader_preset_field: true,
        },
        OptionId::DayBrightness => OptionDef {
            id,
            label_key: "betterclouds.config.entry.dayBrightness",
            label_fallback: "Day Brightness",
            desc_key: Some("betterclouds.config.entry.dayBrightness.description"),
            desc_fallback: "The brightness during daytime",
            control: ControlSpec::FloatSlider {
                min: 0.1,
                max: 4.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: true,
        },
        OptionId::NightBrightness => OptionDef {
            id,
            label_key: "betterclouds.config.entry.nightBrightness",
            label_fallback: "Night Brightness",
            desc_key: Some("betterclouds.config.entry.nightBrightness.description"),
            desc_fallback: "The brightness during nighttime",
            control: ControlSpec::FloatSlider {
                min: 0.1,
                max: 4.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: true,
        },
        OptionId::Saturation => OptionDef {
            id,
            label_key: "betterclouds.config.entry.saturation",
            label_fallback: "Saturation",
            desc_key: Some("betterclouds.config.entry.saturation.description"),
            desc_fallback: "Intensifies or reduces color vibrancy",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 2.0,
                step: 0.05,
                format: SliderFormat::Percent,
            },
            shader_preset_field: true,
        },
        OptionId::TopColor => OptionDef {
            id,
            label_key: "betterclouds.config.entry.topColor",
            label_fallback: "Top Color",
            desc_key: Some("betterclouds.config.entry.topColor.description"),
            desc_fallback: "The top of the clouds transitions towards this color",
            control: ControlSpec::Color,
            shader_preset_field: true,
        },
        OptionId::BottomColor => OptionDef {
            id,
            label_key: "betterclouds.config.entry.bottomColor",
            label_fallback: "Bottom Color",
            desc_key: Some("betterclouds.config.entry.bottomColor.description"),
            desc_fallback: "The bottom of the clouds transitions towards this color",
            control: ControlSpec::Color,
            shader_preset_field: true,
        },
        OptionId::ColorTransitionEnd => OptionDef {
            id,
            label_key: "betterclouds.config.entry.colorTransitionEnd",
            label_fallback: "Color Transition End",
            desc_key: Some("betterclouds.config.entry.colorTransitionEnd.description"),
            desc_fallback: "Percentage along the cloud height range where the color transition finishes",
            control: ControlSpec::FloatSlider {
                min: 0.0,
                max: 1.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: true,
        },
        OptionId::NearCloudFade => OptionDef {
            id,
            label_key: "betterclouds.config.entry.nearCloudFade",
            label_fallback: "Fade close clouds",
            desc_key: Some("betterclouds.config.entry.nearCloudFade.description"),
            desc_fallback: "Fade out clouds that are within 40 blocks of the camera",
            control: ControlSpec::Checkbox,
            shader_preset_field: false,
        },
        OptionId::CelestialBodyHalo => OptionDef {
            id,
            label_key: "betterclouds.config.entry.celestialBodyHalo",
            label_fallback: "Celestial Body Halo",
            desc_key: Some("betterclouds.config.entry.celestialBodyHalo.description"),
            desc_fallback: "A halo around the sun and moon, to simulate MIE scattering",
            control: ControlSpec::Checkbox,
            shader_preset_field: false,
        },
        OptionId::SunHaloSizeMultiplier => OptionDef {
            id,
            label_key: "betterclouds.config.entry.sunHaloSizeMultiplier",
            label_fallback: "Sun Halo Size Multiplier",
            desc_key: Some("betterclouds.config.entry.sunHaloSizeMultiplier.description"),
            desc_fallback: "The final halo size of the Sun is multiplied by this value",
            control: ControlSpec::FloatSlider {
                min: 0.05,
                max: 2.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: false,
        },
        OptionId::MoonHaloSizeMultiplier => OptionDef {
            id,
            label_key: "betterclouds.config.entry.moonHaloSizeMultiplier",
            label_fallback: "Moon Halo Size Multiplier",
            desc_key: Some("betterclouds.config.entry.moonHaloSizeMultiplier.description"),
            desc_fallback: "The final halo size of the Moon is multiplied by this value",
            control: ControlSpec::FloatSlider {
                min: 0.05,
                max: 2.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: false,
        },
        OptionId::UsePersistentBuffers => OptionDef {
            id,
            label_key: "betterclouds.config.entry.usePersistentBuffers",
            label_fallback: "Persistent Buffers",
            desc_key: Some("betterclouds.config.entry.usePersistentBuffers.description"),
            desc_fallback: "Reduces memory allocation",
            control: ControlSpec::Checkbox,
            shader_preset_field: false,
        },
        OptionId::UseFrustumCulling => OptionDef {
            id,
            label_key: "betterclouds.config.entry.useFrustumCulling",
            label_fallback: "Frustum Culling",
            desc_key: Some("betterclouds.config.entry.useFrustumCulling.description"),
            desc_fallback: "Culls clouds not visible to the camera",
            control: ControlSpec::Checkbox,
            shader_preset_field: false,
        },
        OptionId::UseSamplerCaching => OptionDef {
            id,
            label_key: "betterclouds.config.entry.useSamplerCaching",
            label_fallback: "Sampler Caching",
            desc_key: Some("betterclouds.config.entry.useSamplerCaching.description"),
            desc_fallback: "Caches previous cloud generation data for much faster generation",
            control: ControlSpec::Checkbox,
            shader_preset_field: false,
        },
        OptionId::WorldCurvatureSize => OptionDef {
            id,
            label_key: "betterclouds.config.entry.worldCurvatureSize",
            label_fallback: "World Curvature",
            desc_key: Some("betterclouds.config.entry.worldCurvatureSize.description"),
            desc_fallback: "Enables world curvature and disables frustum culling.",
            control: ControlSpec::WorldCurvatureSlider,
            shader_preset_field: true,
        },
        OptionId::SunPathAngle => OptionDef {
            id,
            label_key: "betterclouds.config.entry.sunPathAngle",
            label_fallback: "Sun/Moon Angle",
            desc_key: Some("betterclouds.config.entry.sunPathAngle.description"),
            desc_fallback: "Tilt of the sun/moon rotation axis",
            control: ControlSpec::FloatSlider {
                min: -60.0,
                max: 60.0,
                step: 1.0,
                format: SliderFormat::Degrees,
            },
            shader_preset_field: true,
        },
        OptionId::SunriseStartTime => OptionDef {
            id,
            label_key: "betterclouds.config.entry.sunriseStartTime",
            label_fallback: "Sunrise Start Time",
            desc_key: Some("betterclouds.config.entry.sunriseStartTime.description"),
            desc_fallback: "When the day brightness begins to have an effect",
            control: ControlSpec::IntField {
                min: -6000,
                max: 6000,
            },
            shader_preset_field: true,
        },
        OptionId::SunriseEndTime => OptionDef {
            id,
            label_key: "betterclouds.config.entry.sunriseEndTime",
            label_fallback: "Sunrise End Time",
            desc_key: Some("betterclouds.config.entry.sunriseEndTime.description"),
            desc_fallback: "When the day brightness has full effect",
            control: ControlSpec::IntField {
                min: -6000,
                max: 6000,
            },
            shader_preset_field: true,
        },
        OptionId::SunsetStartTime => OptionDef {
            id,
            label_key: "betterclouds.config.entry.sunsetStartTime",
            label_fallback: "Sunset Start Time",
            desc_key: Some("betterclouds.config.entry.sunsetStartTime.description"),
            desc_fallback: "When the night brightness begins to have an effect",
            control: ControlSpec::IntField {
                min: 6000,
                max: 18000,
            },
            shader_preset_field: true,
        },
        OptionId::SunsetEndTime => OptionDef {
            id,
            label_key: "betterclouds.config.entry.sunsetEndTime",
            label_fallback: "Sunset End Time",
            desc_key: Some("betterclouds.config.entry.sunsetEndTime.description"),
            desc_fallback: "When the night brightness has full effect",
            control: ControlSpec::IntField {
                min: 6000,
                max: 18000,
            },
            shader_preset_field: true,
        },
        OptionId::UpscaleResolutionFactor => OptionDef {
            id,
            label_key: "betterclouds.config.entry.upscaleResolutionFactor",
            label_fallback: "Upscale Resolution",
            desc_key: Some("betterclouds.config.entry.upscaleResolutionFactor.description"),
            desc_fallback: "The resolution factor used for offscreen cloud rendering",
            control: ControlSpec::FloatSlider {
                min: 0.25,
                max: 1.0,
                step: 0.01,
                format: SliderFormat::Percent,
            },
            shader_preset_field: true,
        },
    }
}

// --- Common tab ---
const COMMON_APPEARANCE_OPTS: &[OptionId] = &[
    OptionId::Enabled,
    OptionId::Opacity,
    OptionId::OpacityFactor,
];
const COMMON_GENERATION_OPTS: &[OptionId] = &[
    OptionId::SizeXz,
    OptionId::SizeY,
    OptionId::Spacing,
    OptionId::SamplingScale,
    OptionId::CloudDistance,
];
const COMMON_GROUPS: &[GroupDef] = &[
    GroupDef {
        id: "common.appearance",
        label_key: "betterclouds.config.group.common.appearance",
        label_fallback: "Appearance",
        desc_key: None,
        options: COMMON_APPEARANCE_OPTS,
    },
    GroupDef {
        id: "common.generation",
        label_key: "betterclouds.config.group.common.generation",
        label_fallback: "Generation",
        desc_key: None,
        options: COMMON_GENERATION_OPTS,
    },
];

// --- Generation tab ---
const GENERATION_VISUAL_OPTS: &[OptionId] = &[
    OptionId::RandomPlacement,
    OptionId::Fuzziness,
    OptionId::Sparsity,
    OptionId::YRange,
    OptionId::YOffset,
    OptionId::TimeSource,
    OptionId::BottomSparsity,
    OptionId::Spacing,
    OptionId::SamplingScale,
];
const GENERATION_PERF_OPTS: &[OptionId] = &[OptionId::CloudDistance, OptionId::ChunkSize];
const GENERATION_GROUPS: &[GroupDef] = &[
    GroupDef {
        id: "generation.visual",
        label_key: "betterclouds.config.group.generation.visual",
        label_fallback: "Visual",
        desc_key: None,
        options: GENERATION_VISUAL_OPTS,
    },
    GroupDef {
        id: "generation.performance",
        label_key: "betterclouds.config.group.generation.performance",
        label_fallback: "Performance",
        desc_key: None,
        options: GENERATION_PERF_OPTS,
    },
];

// --- Appearance tab ---
const APPEARANCE_GEOMETRY_OPTS: &[OptionId] = &[
    OptionId::SizeXz,
    OptionId::SizeY,
    OptionId::ScaleFalloffMin,
    OptionId::TravelSpeed,
    OptionId::WindEffectFactor,
    OptionId::WindSpeedFactor,
];
const APPEARANCE_VISIBILITY_OPTS: &[OptionId] = &[
    OptionId::Enabled,
    OptionId::Opacity,
    OptionId::OpacityFactor,
    OptionId::OpacityExponent,
    OptionId::FogRangeFactor,
    OptionId::FogDensityFactor,
    OptionId::FogEndFactor,
];
const APPEARANCE_COLOR_OPTS: &[OptionId] = &[
    OptionId::ColorVariationFactor,
    OptionId::Gamma,
    OptionId::DayBrightness,
    OptionId::NightBrightness,
    OptionId::Saturation,
    OptionId::TopColor,
    OptionId::BottomColor,
    OptionId::ColorTransitionEnd,
];
const APPEARANCE_SKY_OPTS: &[OptionId] = &[
    OptionId::NearCloudFade,
    OptionId::CelestialBodyHalo,
    OptionId::SunHaloSizeMultiplier,
    OptionId::MoonHaloSizeMultiplier,
];
const APPEARANCE_GROUPS: &[GroupDef] = &[
    GroupDef {
        id: "appearance.geometry",
        label_key: "betterclouds.config.group.appearance.geometry",
        label_fallback: "Geometry",
        desc_key: None,
        options: APPEARANCE_GEOMETRY_OPTS,
    },
    GroupDef {
        id: "appearance.visibility",
        label_key: "betterclouds.config.group.appearance.visibility",
        label_fallback: "Visibility",
        desc_key: None,
        options: APPEARANCE_VISIBILITY_OPTS,
    },
    GroupDef {
        id: "appearance.color",
        label_key: "betterclouds.config.group.appearance.color",
        label_fallback: "Color",
        desc_key: None,
        options: APPEARANCE_COLOR_OPTS,
    },
    GroupDef {
        id: "appearance.sky",
        label_key: "betterclouds.config.group.appearance.sky",
        label_fallback: "Sky",
        desc_key: None,
        options: APPEARANCE_SKY_OPTS,
    },
];

// --- Performance tab ---
const PERFORMANCE_GEN_OPTS: &[OptionId] = &[
    OptionId::Spacing,
    OptionId::ChunkSize,
    OptionId::CloudDistance,
    OptionId::Sparsity,
    OptionId::Fuzziness,
];
const PERFORMANCE_TECH_OPTS: &[OptionId] = &[
    OptionId::UsePersistentBuffers,
    OptionId::UseFrustumCulling,
    OptionId::UseSamplerCaching,
];
const PERFORMANCE_GROUPS: &[GroupDef] = &[
    GroupDef {
        id: "performance.generation",
        label_key: "betterclouds.config.group.performance.generation",
        label_fallback: "Generation",
        desc_key: None,
        options: PERFORMANCE_GEN_OPTS,
    },
    GroupDef {
        id: "performance.technical",
        label_key: "betterclouds.config.group.performance.technical",
        label_fallback: "Technical",
        desc_key: None,
        options: PERFORMANCE_TECH_OPTS,
    },
];

// --- Shaders tab (below the custom Presets manager group) ---
const SHADERS_COLOR_OPTS: &[OptionId] = &[
    OptionId::Gamma,
    OptionId::DayBrightness,
    OptionId::NightBrightness,
    OptionId::Saturation,
    OptionId::TopColor,
    OptionId::BottomColor,
    OptionId::ColorTransitionEnd,
];
const SHADERS_MISC_OPTS: &[OptionId] = &[OptionId::WorldCurvatureSize];
const SHADERS_TECH_OPTS: &[OptionId] = &[
    OptionId::SunPathAngle,
    OptionId::SunriseStartTime,
    OptionId::SunriseEndTime,
    OptionId::SunsetStartTime,
    OptionId::SunsetEndTime,
    OptionId::UpscaleResolutionFactor,
];
const SHADERS_GROUPS: &[GroupDef] = &[
    GroupDef {
        id: "shaders.color",
        label_key: "betterclouds.config.group.shaders.color",
        label_fallback: "Color",
        desc_key: None,
        options: SHADERS_COLOR_OPTS,
    },
    GroupDef {
        id: "shaders.misc",
        label_key: "betterclouds.config.group.shaders.misc",
        label_fallback: "Miscellaneous",
        desc_key: None,
        options: SHADERS_MISC_OPTS,
    },
    GroupDef {
        id: "shaders.technical",
        label_key: "betterclouds.config.group.shaders.technical",
        label_fallback: "Technical",
        desc_key: None,
        options: SHADERS_TECH_OPTS,
    },
];

/// Returns the standard option groups displayed on `tab`.
///
/// `Shaders` renders its Presets manager group above these groups; `Noise` and `Compat` render
/// dedicated preset/list groups.
pub fn tab_groups(tab: TabId) -> &'static [GroupDef] {
    match tab {
        TabId::Common => COMMON_GROUPS,
        TabId::Generation => GENERATION_GROUPS,
        TabId::Appearance => APPEARANCE_GROUPS,
        TabId::Performance => PERFORMANCE_GROUPS,
        TabId::Shaders => SHADERS_GROUPS,
        TabId::Noise | TabId::Compat => &[],
    }
}

/// Returns whether the option is editable given the current shader preset lock state.
pub fn is_option_editable(id: OptionId, cfg: &CloudConfig) -> bool {
    let def = option_def(id);
    if !def.shader_preset_field {
        return true;
    }
    cfg.presets
        .get(cfg.selected_preset)
        .map_or(true, |p| p.editable)
}

/// Reads the normalized `[0, 1]` slider fraction for a slider option.
pub fn slider_fraction(id: OptionId, cfg: &CloudConfig, cloud_distance: i32) -> f32 {
    match option_def(id).control {
        ControlSpec::FloatSlider { min, max, .. } => {
            let v = get_float(id, cfg);
            ((v - min) / (max - min)).clamp(0.0, 1.0)
        }
        ControlSpec::IntSlider { min, max, .. } => {
            let v = get_int(id, cfg, cloud_distance);
            ((v - min) as f32 / (max - min) as f32).clamp(0.0, 1.0)
        }
        ControlSpec::WorldCurvatureSlider => {
            let idx = world_curvature_index(cfg.shader_preset.world_curvature_size);
            idx as f32 / (WORLD_CURVATURE_VALUES.len() - 1) as f32
        }
        _ => 0.0,
    }
}

/// Writes a normalized `[0, 1]` slider fraction to `cfg` / `cloud_distance`.
/// Returns `true` when the value actually changed.
pub fn set_slider_fraction(
    id: OptionId,
    fraction: f32,
    cfg: &mut CloudConfig,
    cloud_distance: &mut i32,
) -> bool {
    if !is_option_editable(id, cfg) {
        return false;
    }
    let t = fraction.clamp(0.0, 1.0);
    match option_def(id).control {
        ControlSpec::FloatSlider { min, max, step, .. } => {
            let next = snap_f32(min + t * (max - min), min, max, step);
            set_float(id, next, cfg)
        }
        ControlSpec::IntSlider { min, max, step } => {
            let raw = (min as f32 + t * (max - min) as f32).round() as i32;
            let next = snap_i32(raw, min, max, step);
            set_int(id, next, cfg, cloud_distance)
        }
        ControlSpec::WorldCurvatureSlider => {
            let idx = (t * (WORLD_CURVATURE_VALUES.len() - 1) as f32).round() as usize;
            let next = WORLD_CURVATURE_VALUES[idx.min(WORLD_CURVATURE_VALUES.len() - 1)];
            if cfg.shader_preset.world_curvature_size == next {
                return false;
            }
            cfg.shader_preset.world_curvature_size = next;
            cfg.sync_shader_preset_to_selected();
            true
        }
        _ => false,
    }
}

/// Maps a curvature value to its index in `WORLD_CURVATURE_VALUES` (defaulting to `0` at index 7).
pub fn world_curvature_index(val: i32) -> usize {
    WORLD_CURVATURE_VALUES
        .iter()
        .position(|&v| v == val)
        .unwrap_or(7)
}

/// Formats a slider option's current value for display.
pub fn format_slider_value(
    id: OptionId,
    cfg: &CloudConfig,
    cloud_distance: i32,
    bps_unit: &str,
    off_label: &str,
) -> String {
    match option_def(id).control {
        ControlSpec::FloatSlider { step, format, .. } => {
            let v = get_float(id, cfg);
            match format {
                SliderFormat::Percent => format_percent(v),
                SliderFormat::Times => format_times(v),
                SliderFormat::BlocksPerSecond => format_blocks_per_second(v, bps_unit),
                SliderFormat::Degrees => format_degrees(v),
                SliderFormat::TwoDecimals => format_two_decimals(v),
                SliderFormat::Number => format_number(v, step),
            }
        }
        ControlSpec::IntSlider { .. } => get_int(id, cfg, cloud_distance).to_string(),
        ControlSpec::WorldCurvatureSlider => {
            let v = cfg.shader_preset.world_curvature_size;
            if v == 0 {
                off_label.to_owned()
            } else {
                v.to_string()
            }
        }
        _ => String::new(),
    }
}

/// Reads an integer field option (`sunriseStartTime`, `sunsetEndTime`, ...).
pub fn get_int_field(id: OptionId, cfg: &CloudConfig) -> i32 {
    match id {
        OptionId::SunriseStartTime => cfg.shader_preset.sunrise_start_time,
        OptionId::SunriseEndTime => cfg.shader_preset.sunrise_end_time,
        OptionId::SunsetStartTime => cfg.shader_preset.sunset_start_time,
        OptionId::SunsetEndTime => cfg.shader_preset.sunset_end_time,
        _ => 0,
    }
}

/// Writes an integer field option, clamping to its valid range and syncing to the active preset.
pub fn set_int_field(id: OptionId, value: i32, cfg: &mut CloudConfig) -> bool {
    if !is_option_editable(id, cfg) {
        return false;
    }
    let ControlSpec::IntField { min, max } = option_def(id).control else {
        return false;
    };
    let clamped = value.clamp(min, max);
    let slot = match id {
        OptionId::SunriseStartTime => &mut cfg.shader_preset.sunrise_start_time,
        OptionId::SunriseEndTime => &mut cfg.shader_preset.sunrise_end_time,
        OptionId::SunsetStartTime => &mut cfg.shader_preset.sunset_start_time,
        OptionId::SunsetEndTime => &mut cfg.shader_preset.sunset_end_time,
        _ => return false,
    };
    if *slot == clamped {
        return false;
    }
    *slot = clamped;
    cfg.sync_shader_preset_to_selected();
    true
}

/// Reads a boolean option value.
pub fn get_bool(id: OptionId, cfg: &CloudConfig) -> bool {
    match id {
        OptionId::Enabled => cfg.enabled,
        OptionId::NearCloudFade => cfg.near_cloud_fade,
        OptionId::CelestialBodyHalo => cfg.celestial_body_halo,
        OptionId::UsePersistentBuffers => cfg.use_persistent_buffers,
        OptionId::UseFrustumCulling => cfg.use_frustum_culling,
        OptionId::UseSamplerCaching => cfg.use_sampler_caching,
        _ => false,
    }
}

/// Toggles a boolean option and returns `true` if modified.
pub fn toggle_bool(id: OptionId, cfg: &mut CloudConfig) -> bool {
    let slot = match id {
        OptionId::Enabled => &mut cfg.enabled,
        OptionId::NearCloudFade => &mut cfg.near_cloud_fade,
        OptionId::CelestialBodyHalo => &mut cfg.celestial_body_halo,
        OptionId::UsePersistentBuffers => &mut cfg.use_persistent_buffers,
        OptionId::UseFrustumCulling => &mut cfg.use_frustum_culling,
        OptionId::UseSamplerCaching => &mut cfg.use_sampler_caching,
        _ => return false,
    };
    *slot = !*slot;
    true
}

/// Returns `(lang_key, fallback)` for the active [`TimeSource`].
pub fn time_source_label(ts: TimeSource) -> (&'static str, &'static str) {
    match ts {
        TimeSource::World => (
            "betterclouds.config.entry.timeSource.option.world",
            "World time",
        ),
        TimeSource::Playtime => (
            "betterclouds.config.entry.timeSource.option.playtime",
            "Time played in world",
        ),
        TimeSource::Renderer => (
            "betterclouds.config.entry.timeSource.option.renderer",
            "Renderer elapsed time",
        ),
    }
}

/// Cycles `TimeSource` forward (`delta > 0`) or backward (`delta < 0`).
pub fn cycle_time_source(cfg: &mut CloudConfig, forward: bool) -> bool {
    cfg.time_source = match (cfg.time_source, forward) {
        (TimeSource::World, true) => TimeSource::Playtime,
        (TimeSource::Playtime, true) => TimeSource::Renderer,
        (TimeSource::Renderer, true) => TimeSource::World,
        (TimeSource::World, false) => TimeSource::Renderer,
        (TimeSource::Playtime, false) => TimeSource::World,
        (TimeSource::Renderer, false) => TimeSource::Playtime,
    };
    true
}

/// Reads an RGB color option (`topColor` or `bottomColor`).
pub fn get_color(id: OptionId, cfg: &CloudConfig) -> [f32; 3] {
    match id {
        OptionId::TopColor => cfg.shader_preset.top_color,
        OptionId::BottomColor => cfg.shader_preset.bottom_color,
        _ => [1.0, 1.0, 1.0],
    }
}

/// Writes an RGB color option and keeps the active editable shader preset synced.
pub fn set_color(id: OptionId, rgb: [f32; 3], cfg: &mut CloudConfig) -> bool {
    if !is_option_editable(id, cfg) {
        return false;
    }
    let clamped = [
        rgb[0].clamp(0.0, 1.0),
        rgb[1].clamp(0.0, 1.0),
        rgb[2].clamp(0.0, 1.0),
    ];
    let slot = match id {
        OptionId::TopColor => &mut cfg.shader_preset.top_color,
        OptionId::BottomColor => &mut cfg.shader_preset.bottom_color,
        _ => return false,
    };
    if (slot[0] - clamped[0]).abs() <= 1e-5
        && (slot[1] - clamped[1]).abs() <= 1e-5
        && (slot[2] - clamped[2]).abs() <= 1e-5
    {
        return false;
    }
    *slot = clamped;
    cfg.sync_shader_preset_to_selected();
    true
}

/// Returns `true` when the option's current value differs from Better Clouds 1.15.2's default.
pub fn is_modified(id: OptionId, cfg: &CloudConfig, cloud_distance: i32) -> bool {
    let def = CloudConfig::default();
    match id {
        OptionId::Enabled => cfg.enabled != def.enabled,
        OptionId::Opacity => (cfg.shader_preset.opacity - def.shader_preset.opacity).abs() > 1e-4,
        OptionId::OpacityFactor => {
            (cfg.shader_preset.opacity_factor - def.shader_preset.opacity_factor).abs() > 1e-4
        }
        OptionId::OpacityExponent => {
            (cfg.shader_preset.opacity_exponent - def.shader_preset.opacity_exponent).abs() > 1e-4
        }
        OptionId::SizeXz => (cfg.size_xz - def.size_xz).abs() > 1e-4,
        OptionId::SizeY => (cfg.size_y - def.size_y).abs() > 1e-4,
        OptionId::Spacing => (cfg.spacing - def.spacing).abs() > 1e-4,
        OptionId::SamplingScale => (cfg.sampling_scale - def.sampling_scale).abs() > 1e-4,
        OptionId::CloudDistance => cloud_distance != DEFAULT_CLOUD_DISTANCE,
        OptionId::RandomPlacement => (cfg.random_placement - def.random_placement).abs() > 1e-4,
        OptionId::Fuzziness => (cfg.fuzziness - def.fuzziness).abs() > 1e-4,
        OptionId::Sparsity => (cfg.sparsity - def.sparsity).abs() > 1e-4,
        OptionId::BottomSparsity => (cfg.bottom_sparsity - def.bottom_sparsity).abs() > 1e-4,
        OptionId::YRange => (cfg.y_range - def.y_range).abs() > 1e-4,
        OptionId::YOffset => (cfg.y_offset - def.y_offset).abs() > 1e-4,
        OptionId::TimeSource => cfg.time_source != def.time_source,
        OptionId::ChunkSize => cfg.chunk_size != def.chunk_size,
        OptionId::ScaleFalloffMin => (cfg.scale_falloff_min - def.scale_falloff_min).abs() > 1e-4,
        OptionId::TravelSpeed => (cfg.travel_speed - def.travel_speed).abs() > 1e-4,
        OptionId::WindEffectFactor => {
            (cfg.wind_effect_factor - def.wind_effect_factor).abs() > 1e-4
        }
        OptionId::WindSpeedFactor => (cfg.wind_speed_factor - def.wind_speed_factor).abs() > 1e-4,
        OptionId::FogRangeFactor => (cfg.fog_range_factor - def.fog_range_factor).abs() > 1e-4,
        OptionId::FogDensityFactor => {
            (cfg.fog_density_factor - def.fog_density_factor).abs() > 1e-4
        }
        OptionId::FogEndFactor => (cfg.fog_end_factor - def.fog_end_factor).abs() > 1e-4,
        OptionId::ColorVariationFactor => {
            (cfg.color_variation_factor - def.color_variation_factor).abs() > 1e-4
        }
        OptionId::Gamma => (cfg.shader_preset.gamma - def.shader_preset.gamma).abs() > 1e-4,
        OptionId::DayBrightness => {
            (cfg.shader_preset.day_brightness - def.shader_preset.day_brightness).abs() > 1e-4
        }
        OptionId::NightBrightness => {
            (cfg.shader_preset.night_brightness - def.shader_preset.night_brightness).abs() > 1e-4
        }
        OptionId::Saturation => {
            (cfg.shader_preset.saturation - def.shader_preset.saturation).abs() > 1e-4
        }
        OptionId::TopColor => color_diff(cfg.shader_preset.top_color, def.shader_preset.top_color),
        OptionId::BottomColor => {
            color_diff(cfg.shader_preset.bottom_color, def.shader_preset.bottom_color)
        }
        OptionId::ColorTransitionEnd => {
            (cfg.shader_preset.color_transition_end - def.shader_preset.color_transition_end).abs()
                > 1e-4
        }
        OptionId::NearCloudFade => cfg.near_cloud_fade != def.near_cloud_fade,
        OptionId::CelestialBodyHalo => cfg.celestial_body_halo != def.celestial_body_halo,
        OptionId::SunHaloSizeMultiplier => {
            (cfg.sun_halo_size_multiplier - def.sun_halo_size_multiplier).abs() > 1e-4
        }
        OptionId::MoonHaloSizeMultiplier => {
            (cfg.moon_halo_size_multiplier - def.moon_halo_size_multiplier).abs() > 1e-4
        }
        OptionId::UsePersistentBuffers => cfg.use_persistent_buffers != def.use_persistent_buffers,
        OptionId::UseFrustumCulling => cfg.use_frustum_culling != def.use_frustum_culling,
        OptionId::UseSamplerCaching => cfg.use_sampler_caching != def.use_sampler_caching,
        OptionId::WorldCurvatureSize => {
            cfg.shader_preset.world_curvature_size != def.shader_preset.world_curvature_size
        }
        OptionId::SunPathAngle => {
            (cfg.shader_preset.sun_path_angle - def.shader_preset.sun_path_angle).abs() > 1e-4
        }
        OptionId::SunriseStartTime => {
            cfg.shader_preset.sunrise_start_time != def.shader_preset.sunrise_start_time
        }
        OptionId::SunriseEndTime => {
            cfg.shader_preset.sunrise_end_time != def.shader_preset.sunrise_end_time
        }
        OptionId::SunsetStartTime => {
            cfg.shader_preset.sunset_start_time != def.shader_preset.sunset_start_time
        }
        OptionId::SunsetEndTime => {
            cfg.shader_preset.sunset_end_time != def.shader_preset.sunset_end_time
        }
        OptionId::UpscaleResolutionFactor => {
            (cfg.shader_preset.upscale_resolution_factor
                - def.shader_preset.upscale_resolution_factor)
                .abs()
                > 1e-4
        }
    }
}

fn color_diff(a: [f32; 3], b: [f32; 3]) -> bool {
    (a[0] - b[0]).abs() > 2e-3 || (a[1] - b[1]).abs() > 2e-3 || (a[2] - b[2]).abs() > 2e-3
}

/// Resets one option back to its Better Clouds 1.15.2 default.
/// Returns `true` if a value changed.
pub fn reset_option(id: OptionId, cfg: &mut CloudConfig, cloud_distance: &mut i32) -> bool {
    if !is_option_editable(id, cfg) {
        return false;
    }
    let def = CloudConfig::default();
    match id {
        OptionId::Enabled => set_bool(id, def.enabled, cfg),
        OptionId::Opacity => set_float(id, def.shader_preset.opacity, cfg),
        OptionId::OpacityFactor => set_float(id, def.shader_preset.opacity_factor, cfg),
        OptionId::OpacityExponent => set_float(id, def.shader_preset.opacity_exponent, cfg),
        OptionId::SizeXz => set_float(id, def.size_xz, cfg),
        OptionId::SizeY => set_float(id, def.size_y, cfg),
        OptionId::Spacing => set_float(id, def.spacing, cfg),
        OptionId::SamplingScale => set_float(id, def.sampling_scale, cfg),
        OptionId::CloudDistance => set_int(id, DEFAULT_CLOUD_DISTANCE, cfg, cloud_distance),
        OptionId::RandomPlacement => set_float(id, def.random_placement, cfg),
        OptionId::Fuzziness => set_float(id, def.fuzziness, cfg),
        OptionId::Sparsity => set_float(id, def.sparsity, cfg),
        OptionId::BottomSparsity => set_float(id, def.bottom_sparsity, cfg),
        OptionId::YRange => set_float(id, def.y_range, cfg),
        OptionId::YOffset => set_float(id, def.y_offset, cfg),
        OptionId::TimeSource => {
            if cfg.time_source == def.time_source {
                return false;
            }
            cfg.time_source = def.time_source;
            true
        }
        OptionId::ChunkSize => set_int(id, def.chunk_size, cfg, cloud_distance),
        OptionId::ScaleFalloffMin => set_float(id, def.scale_falloff_min, cfg),
        OptionId::TravelSpeed => set_float(id, def.travel_speed, cfg),
        OptionId::WindEffectFactor => set_float(id, def.wind_effect_factor, cfg),
        OptionId::WindSpeedFactor => set_float(id, def.wind_speed_factor, cfg),
        OptionId::FogRangeFactor => set_float(id, def.fog_range_factor, cfg),
        OptionId::FogDensityFactor => set_float(id, def.fog_density_factor, cfg),
        OptionId::FogEndFactor => set_float(id, def.fog_end_factor, cfg),
        OptionId::ColorVariationFactor => set_float(id, def.color_variation_factor, cfg),
        OptionId::Gamma => set_float(id, def.shader_preset.gamma, cfg),
        OptionId::DayBrightness => set_float(id, def.shader_preset.day_brightness, cfg),
        OptionId::NightBrightness => set_float(id, def.shader_preset.night_brightness, cfg),
        OptionId::Saturation => set_float(id, def.shader_preset.saturation, cfg),
        OptionId::TopColor => set_color(id, def.shader_preset.top_color, cfg),
        OptionId::BottomColor => set_color(id, def.shader_preset.bottom_color, cfg),
        OptionId::ColorTransitionEnd => set_float(id, def.shader_preset.color_transition_end, cfg),
        OptionId::NearCloudFade => set_bool(id, def.near_cloud_fade, cfg),
        OptionId::CelestialBodyHalo => set_bool(id, def.celestial_body_halo, cfg),
        OptionId::SunHaloSizeMultiplier => set_float(id, def.sun_halo_size_multiplier, cfg),
        OptionId::MoonHaloSizeMultiplier => set_float(id, def.moon_halo_size_multiplier, cfg),
        OptionId::UsePersistentBuffers => set_bool(id, def.use_persistent_buffers, cfg),
        OptionId::UseFrustumCulling => set_bool(id, def.use_frustum_culling, cfg),
        OptionId::UseSamplerCaching => set_bool(id, def.use_sampler_caching, cfg),
        OptionId::WorldCurvatureSize => {
            if cfg.shader_preset.world_curvature_size == def.shader_preset.world_curvature_size {
                return false;
            }
            cfg.shader_preset.world_curvature_size = def.shader_preset.world_curvature_size;
            cfg.sync_shader_preset_to_selected();
            true
        }
        OptionId::SunPathAngle => set_float(id, def.shader_preset.sun_path_angle, cfg),
        OptionId::SunriseStartTime => set_int_field(id, def.shader_preset.sunrise_start_time, cfg),
        OptionId::SunriseEndTime => set_int_field(id, def.shader_preset.sunrise_end_time, cfg),
        OptionId::SunsetStartTime => set_int_field(id, def.shader_preset.sunset_start_time, cfg),
        OptionId::SunsetEndTime => set_int_field(id, def.shader_preset.sunset_end_time, cfg),
        OptionId::UpscaleResolutionFactor => {
            set_float(id, def.shader_preset.upscale_resolution_factor, cfg)
        }
    }
}

fn set_bool(id: OptionId, value: bool, cfg: &mut CloudConfig) -> bool {
    let slot = match id {
        OptionId::Enabled => &mut cfg.enabled,
        OptionId::NearCloudFade => &mut cfg.near_cloud_fade,
        OptionId::CelestialBodyHalo => &mut cfg.celestial_body_halo,
        OptionId::UsePersistentBuffers => &mut cfg.use_persistent_buffers,
        OptionId::UseFrustumCulling => &mut cfg.use_frustum_culling,
        OptionId::UseSamplerCaching => &mut cfg.use_sampler_caching,
        _ => return false,
    };
    if *slot == value {
        return false;
    }
    *slot = value;
    true
}

fn get_float(id: OptionId, cfg: &CloudConfig) -> f32 {
    match id {
        OptionId::Opacity => cfg.shader_preset.opacity,
        OptionId::OpacityFactor => cfg.shader_preset.opacity_factor,
        OptionId::OpacityExponent => cfg.shader_preset.opacity_exponent,
        OptionId::SizeXz => cfg.size_xz,
        OptionId::SizeY => cfg.size_y,
        OptionId::Spacing => cfg.spacing,
        OptionId::SamplingScale => cfg.sampling_scale,
        OptionId::RandomPlacement => cfg.random_placement,
        OptionId::Fuzziness => cfg.fuzziness,
        OptionId::Sparsity => cfg.sparsity,
        OptionId::BottomSparsity => cfg.bottom_sparsity,
        OptionId::YRange => cfg.y_range,
        OptionId::YOffset => cfg.y_offset,
        OptionId::ScaleFalloffMin => cfg.scale_falloff_min,
        OptionId::TravelSpeed => cfg.travel_speed,
        OptionId::WindEffectFactor => cfg.wind_effect_factor,
        OptionId::WindSpeedFactor => cfg.wind_speed_factor,
        OptionId::FogRangeFactor => cfg.fog_range_factor,
        OptionId::FogDensityFactor => cfg.fog_density_factor,
        OptionId::FogEndFactor => cfg.fog_end_factor,
        OptionId::ColorVariationFactor => cfg.color_variation_factor,
        OptionId::Gamma => cfg.shader_preset.gamma,
        OptionId::DayBrightness => cfg.shader_preset.day_brightness,
        OptionId::NightBrightness => cfg.shader_preset.night_brightness,
        OptionId::Saturation => cfg.shader_preset.saturation,
        OptionId::ColorTransitionEnd => cfg.shader_preset.color_transition_end,
        OptionId::SunHaloSizeMultiplier => cfg.sun_halo_size_multiplier,
        OptionId::MoonHaloSizeMultiplier => cfg.moon_halo_size_multiplier,
        OptionId::SunPathAngle => cfg.shader_preset.sun_path_angle,
        OptionId::UpscaleResolutionFactor => cfg.shader_preset.upscale_resolution_factor,
        _ => 0.0,
    }
}

fn set_float(id: OptionId, value: f32, cfg: &mut CloudConfig) -> bool {
    let slot = match id {
        OptionId::Opacity => &mut cfg.shader_preset.opacity,
        OptionId::OpacityFactor => &mut cfg.shader_preset.opacity_factor,
        OptionId::OpacityExponent => &mut cfg.shader_preset.opacity_exponent,
        OptionId::SizeXz => &mut cfg.size_xz,
        OptionId::SizeY => &mut cfg.size_y,
        OptionId::Spacing => &mut cfg.spacing,
        OptionId::SamplingScale => &mut cfg.sampling_scale,
        OptionId::RandomPlacement => &mut cfg.random_placement,
        OptionId::Fuzziness => &mut cfg.fuzziness,
        OptionId::Sparsity => &mut cfg.sparsity,
        OptionId::BottomSparsity => &mut cfg.bottom_sparsity,
        OptionId::YRange => &mut cfg.y_range,
        OptionId::YOffset => &mut cfg.y_offset,
        OptionId::ScaleFalloffMin => &mut cfg.scale_falloff_min,
        OptionId::TravelSpeed => &mut cfg.travel_speed,
        OptionId::WindEffectFactor => &mut cfg.wind_effect_factor,
        OptionId::WindSpeedFactor => &mut cfg.wind_speed_factor,
        OptionId::FogRangeFactor => &mut cfg.fog_range_factor,
        OptionId::FogDensityFactor => &mut cfg.fog_density_factor,
        OptionId::FogEndFactor => &mut cfg.fog_end_factor,
        OptionId::ColorVariationFactor => &mut cfg.color_variation_factor,
        OptionId::Gamma => &mut cfg.shader_preset.gamma,
        OptionId::DayBrightness => &mut cfg.shader_preset.day_brightness,
        OptionId::NightBrightness => &mut cfg.shader_preset.night_brightness,
        OptionId::Saturation => &mut cfg.shader_preset.saturation,
        OptionId::ColorTransitionEnd => &mut cfg.shader_preset.color_transition_end,
        OptionId::SunHaloSizeMultiplier => &mut cfg.sun_halo_size_multiplier,
        OptionId::MoonHaloSizeMultiplier => &mut cfg.moon_halo_size_multiplier,
        OptionId::SunPathAngle => &mut cfg.shader_preset.sun_path_angle,
        OptionId::UpscaleResolutionFactor => &mut cfg.shader_preset.upscale_resolution_factor,
        _ => return false,
    };
    if (*slot - value).abs() <= 1e-6 {
        return false;
    }
    *slot = value;
    if option_def(id).shader_preset_field {
        cfg.sync_shader_preset_to_selected();
    }
    true
}

fn get_int(id: OptionId, cfg: &CloudConfig, cloud_distance: i32) -> i32 {
    match id {
        OptionId::CloudDistance => cloud_distance.clamp(MIN_CLOUD_DISTANCE, MAX_CLOUD_DISTANCE),
        OptionId::ChunkSize => cfg.chunk_size.clamp(16, 128),
        _ => 0,
    }
}

fn set_int(id: OptionId, value: i32, cfg: &mut CloudConfig, cloud_distance: &mut i32) -> bool {
    match id {
        OptionId::CloudDistance => {
            let clamped = value.clamp(MIN_CLOUD_DISTANCE, MAX_CLOUD_DISTANCE);
            if *cloud_distance == clamped {
                return false;
            }
            *cloud_distance = clamped;
            true
        }
        OptionId::ChunkSize => {
            let clamped = value.clamp(16, 128);
            if cfg.chunk_size == clamped {
                return false;
            }
            cfg.chunk_size = clamped;
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_generation_appearance_performance_match_reference_order() {
        // Common
        let common = tab_groups(TabId::Common);
        assert_eq!(common.len(), 2);
        assert_eq!(
            common[0].options,
            &[OptionId::Enabled, OptionId::Opacity, OptionId::OpacityFactor]
        );
        assert_eq!(
            common[1].options,
            &[
                OptionId::SizeXz,
                OptionId::SizeY,
                OptionId::Spacing,
                OptionId::SamplingScale,
                OptionId::CloudDistance,
            ]
        );

        // Generation
        let gen_groups = tab_groups(TabId::Generation);
        assert_eq!(gen_groups.len(), 2);
        assert_eq!(
            gen_groups[0].options,
            &[
                OptionId::RandomPlacement,
                OptionId::Fuzziness,
                OptionId::Sparsity,
                OptionId::YRange,
                OptionId::YOffset,
                OptionId::TimeSource,
                OptionId::BottomSparsity,
                OptionId::Spacing,
                OptionId::SamplingScale,
            ]
        );
        assert_eq!(
            gen_groups[1].options,
            &[OptionId::CloudDistance, OptionId::ChunkSize]
        );

        // Appearance
        let app = tab_groups(TabId::Appearance);
        assert_eq!(app.len(), 4);
        assert_eq!(
            app[0].options,
            &[
                OptionId::SizeXz,
                OptionId::SizeY,
                OptionId::ScaleFalloffMin,
                OptionId::TravelSpeed,
                OptionId::WindEffectFactor,
                OptionId::WindSpeedFactor,
            ]
        );
        assert_eq!(
            app[1].options,
            &[
                OptionId::Enabled,
                OptionId::Opacity,
                OptionId::OpacityFactor,
                OptionId::OpacityExponent,
                OptionId::FogRangeFactor,
                OptionId::FogDensityFactor,
                OptionId::FogEndFactor,
            ]
        );
        assert_eq!(
            app[2].options,
            &[
                OptionId::ColorVariationFactor,
                OptionId::Gamma,
                OptionId::DayBrightness,
                OptionId::NightBrightness,
                OptionId::Saturation,
                OptionId::TopColor,
                OptionId::BottomColor,
                OptionId::ColorTransitionEnd,
            ]
        );
        assert_eq!(
            app[3].options,
            &[
                OptionId::NearCloudFade,
                OptionId::CelestialBodyHalo,
                OptionId::SunHaloSizeMultiplier,
                OptionId::MoonHaloSizeMultiplier,
            ]
        );

        // Performance
        let perf = tab_groups(TabId::Performance);
        assert_eq!(perf.len(), 2);
        assert_eq!(
            perf[0].options,
            &[
                OptionId::Spacing,
                OptionId::ChunkSize,
                OptionId::CloudDistance,
                OptionId::Sparsity,
                OptionId::Fuzziness,
            ]
        );
        assert_eq!(
            perf[1].options,
            &[
                OptionId::UsePersistentBuffers,
                OptionId::UseFrustumCulling,
                OptionId::UseSamplerCaching,
            ]
        );
    }

    #[test]
    fn sliders_colors_and_checkboxes_apply_and_reset_accurately() {
        let mut cfg = CloudConfig::default();
        let mut dist = DEFAULT_CLOUD_DISTANCE;

        assert!(!is_modified(OptionId::Opacity, &cfg, dist));
        assert!(set_slider_fraction(OptionId::Opacity, 0.5, &mut cfg, &mut dist));
        assert_eq!(cfg.shader_preset.opacity, 0.5);
        assert!(reset_option(OptionId::Opacity, &mut cfg, &mut dist));
        assert!(!is_modified(OptionId::Opacity, &cfg, dist));

        // Cloud distance 2..128
        assert!(set_slider_fraction(OptionId::CloudDistance, 0.0, &mut cfg, &mut dist));
        assert_eq!(dist, 2);
        assert!(reset_option(OptionId::CloudDistance, &mut cfg, &mut dist));
        assert_eq!(dist, 128);

        // Travel speed blocks/s
        assert_eq!(
            format_slider_value(OptionId::TravelSpeed, &cfg, dist, "%s bps", "OFF"),
            "0.6 bps"
        );

        // World curvature 15-step discrete slider
        assert_eq!(
            format_slider_value(OptionId::WorldCurvatureSize, &cfg, dist, "%s bps", "OFF"),
            "OFF"
        );
        assert!(set_slider_fraction(OptionId::WorldCurvatureSize, 0.0, &mut cfg, &mut dist));
        assert_eq!(cfg.shader_preset.world_curvature_size, -11);
        assert_eq!(
            format_slider_value(OptionId::WorldCurvatureSize, &cfg, dist, "%s bps", "OFF"),
            "-11"
        );
        assert!(reset_option(OptionId::WorldCurvatureSize, &mut cfg, &mut dist));
        assert_eq!(cfg.shader_preset.world_curvature_size, 0);

        // Integer tick fields clamp accurately
        assert!(set_int_field(OptionId::SunriseStartTime, -9999, &mut cfg));
        assert_eq!(cfg.shader_preset.sunrise_start_time, -6000);
        assert!(set_int_field(OptionId::SunsetEndTime, 25000, &mut cfg));
        assert_eq!(cfg.shader_preset.sunset_end_time, 18000);
        assert!(reset_option(OptionId::SunriseStartTime, &mut cfg, &mut dist));
        assert_eq!(cfg.shader_preset.sunrise_start_time, -785);

        // Color options preserve exact default #FFFFFF and #BFBFBF ([0.75; 3])
        assert!(!is_modified(OptionId::BottomColor, &cfg, dist));
        assert!(set_color(OptionId::BottomColor, [0.2, 0.4, 0.8], &mut cfg));
        assert!(is_modified(OptionId::BottomColor, &cfg, dist));
        assert!(reset_option(OptionId::BottomColor, &mut cfg, &mut dist));
        assert_eq!(cfg.shader_preset.bottom_color, [0.75, 0.75, 0.75]);
        assert!(!is_modified(OptionId::BottomColor, &cfg, dist));

        // TimeSource cycle & reset
        assert!(cycle_time_source(&mut cfg, true));
        assert_eq!(cfg.time_source, TimeSource::Playtime);
        assert!(reset_option(OptionId::TimeSource, &mut cfg, &mut dist));
        assert_eq!(cfg.time_source, TimeSource::World);
    }
}
