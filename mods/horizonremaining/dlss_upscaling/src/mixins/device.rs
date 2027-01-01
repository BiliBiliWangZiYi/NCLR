fn dlss_device(req: &mut VulkanDeviceRequest) {
    // Always, so that DLSS can be turned on without restarting; a graphics card without them skips them.
    #[cfg(windows)]
    for name in &dlss_upscaling::EXTENSIONS[..3] {
        req.request_device_extension(*name);
    }
}
