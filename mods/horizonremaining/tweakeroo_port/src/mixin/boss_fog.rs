// `MixinLerpingBossEvent` and `MixinBossHealthOverlay`: no boss fog.
fn tw_boss_fog(value: bool) -> bool {
    value && !mod_tweakeroo_port::flags::disabled(mod_tweakeroo_port::options::dis::BOSS_FOG)
}
