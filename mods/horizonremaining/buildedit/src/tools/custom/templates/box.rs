r#"tool {
    name = "My Box",
    about = "Builds walls round a box of two corners. Say here what your tool does and when to use it.",
    icon = { light = "M5 5H19V19H5Z", amber = "M2 16H8V22H2ZM16 2H22V8H16Z" },
    kind = "box",
    options = {
        { id = "wall", name = "Wall", type = "blocks", default = { { "stone_bricks", 4 }, "cracked_stone_bricks" },
            about = "What the walls are built of, drawn by its share." },
        { id = "height", name = "Height", type = "number", min = 1, max = 32, default = 4,
            about = "How high the walls are." },
    },
}

-- box.min and box.max are the corners, box.size its size.
function run(box)
    for y = box.min.y + 1, box.min.y + options.height do
        for x = box.min.x, box.max.x do
            setBlock(x, y, box.min.z, options.wall)
            setBlock(x, y, box.max.z, options.wall)
        end
        for z = box.min.z, box.max.z do
            setBlock(box.min.x, y, z, options.wall)
            setBlock(box.max.x, y, z, options.wall)
        end
    end
end
"#
