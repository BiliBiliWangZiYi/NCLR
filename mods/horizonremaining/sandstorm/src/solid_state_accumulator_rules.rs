#[cfg(test)]
mod solid_state_accumulator_rules {
    use std::fs;
    use std::path::PathBuf;

    const JAVA: &str = "src/main/java/com/fhfelipefh/sandstorm";

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    fn read(relative: &str) -> String {
        let path = repo_root().join(relative);
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[ignore = "requires upstream Java sources that are not part of the packaged native mod"]
    #[test]
    fn test_manager_registration_and_aggregation() {
        let manager = read(&format!("{JAVA}/content/block/SolidStateAccumulatorManager.java"));
        for method in [
            "registerAccumulator(",
            "unregisterAccumulator(",
            "getAccumulators(",
            "getTotalStoredEnergy(",
            "getTotalCapacity(",
            "getDischargingAccumulatorCount(",
        ] {
            assert!(manager.contains(method), "{method}");
        }
    }

    #[ignore = "requires upstream Java sources that are not part of the packaged native mod"]
    #[test]
    fn test_discharge_radius48_blocks() {
        let manager = read(&format!("{JAVA}/content/block/SolidStateAccumulatorManager.java"));
        assert!(manager.contains("DISCHARGE_TRANSFER_RATE"));
        assert!(manager.contains("getWptChargeAt("));
    }

    #[ignore = "requires upstream Java sources that are not part of the packaged native mod"]
    #[test]
    fn test_block_state_properties() {
        let block = read(&format!("{JAVA}/content/block/SolidStateAccumulatorBlock.java"));
        assert!(block.contains("CHARGE_LEVEL"));
        assert!(block.contains("MODE"));
        assert!(block.contains("FACING"));

        let registry = read(&format!("{JAVA}/content/block/SandStormBlocks.java"));
        assert!(registry.contains("\"solid_state_accumulator\""));
    }

    #[ignore = "requires upstream Java sources that are not part of the packaged native mod"]
    #[test]
    fn test_menu_data_synchronization() {
        let menu = read(&format!("{JAVA}/content/gui/SolidStateAccumulatorMenu.java"));
        for method in ["getStoredEnergy()", "getMaxEnergy()", "getMode()", "isDischarging()", "isCharging()", "getChargePercentage()", "stillValid("] {
            assert!(menu.contains(method), "{method}");
        }
    }
}
