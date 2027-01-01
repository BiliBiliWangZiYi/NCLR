r#"tool {
    name = "My Operation",
    about = "Replaces some of the selected blocks. Say here what your operation does and when to use it.",
    icon = { light = "M3 8V3H8M16 3H21V8M21 16V21H16M8 21H3V16", amber = "M8 8H16V16H8Z" },
    kind = "operation",
    options = {
        { id = "amount", name = "Amount", type = "number", min = 0.0, max = 1.0, default = 0.5,
            about = "How many of the blocks are replaced." },
        { id = "to", name = "Replace with", type = "blocks", default = { "andesite", "stone" },
            about = "What they turn into, drawn by its share." },
    },
}

-- Called with the box round the selection; isSelected says which blocks belong to it.
function run(box)
    for y = box.min.y, box.max.y do
        for z = box.min.z, box.max.z do
            for x = box.min.x, box.max.x do
                if isSelected(x, y, z) and isSolid(getBlock(x, y, z)) and chance(options.amount) then
                    setBlock(x, y, z, options.to)
                end
            end
        end
    end
end
"#
