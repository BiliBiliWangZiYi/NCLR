r#"tool {
    name = "My Brush",
    about = "Puts blocks on top of the ground. Say here what your tool does and when to use it.",
    icon = { light = "M3 20.500H21", amber = "M12 4L16.5 6.500V12L12 14.500L7.5 12V6.500Z" },
    kind = "brush",
    options = {
        { id = "amount", name = "Amount", type = "number", min = 0.0, max = 1.0, default = 0.3,
            about = "How many places get a block." },
        { id = "block", name = "Block", type = "block", default = "moss_carpet",
            about = "What is placed." },
    },
}

-- Called once for every block of the brush. What it returns is placed there;
-- nothing returned leaves the block as it is.
function paint(x, y, z)
    if isAir(getBlock(x, y, z)) and isSolid(getBlock(x, y - 1, z)) and chance(options.amount) then
        return options.block
    end
end
"#
