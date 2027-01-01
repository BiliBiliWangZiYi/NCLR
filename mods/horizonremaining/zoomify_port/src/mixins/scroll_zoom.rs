fn scroll_zoom(steps: [i32; 2], result: bool) -> bool {
    // MouseMixin.scrollStepCounter
    result || mod_zoomify_port::hooks::scroll(steps[0] + steps[1])
}
