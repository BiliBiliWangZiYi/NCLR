// disableEntityRenderInterpolation: `LinearInterpolationHandler.setInterpolationLength(0)`.
fn tm_entity_lerp(value: (), this: &mut Game<'_>, id: i32) {
    if ::mod_tweakermore::flags::on("disableEntityRenderInterpolation")
        && let Some(lerp) = this.remote.as_mut().and_then(|r| r.lerps.get_mut(&id))
    {
        lerp.steps = lerp.steps.min(1);
    }
    value
}
