fn hide_chart_lines() -> ::core::ops::ControlFlow<[String; 3]> {
    if mod_betterf3_port::takes_over() {
        ::core::ops::ControlFlow::Break([String::new(), String::new(), String::new()])
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
