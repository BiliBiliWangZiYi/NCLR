r#"tool {
    name = "My Points",
    about = "Lays a curve through the points you click. Say here what your tool does and when to use it.",
    icon = { light = "M4 19C8 4 16 20 20 5", amber = "M4 16L7 19L4 22L1 19ZM20 2L23 5L20 8L17 5Z" },
    kind = "points",
    points = { 2, 20 },
    options = {
        { id = "block", name = "Block", type = "block", default = "oak_planks",
            about = "What the curve is made of." },
        { id = "raise", name = "Raise", type = "number", min = 0, max = 20, default = 1,
            about = "How many blocks it lies above the points." },
    },
}

-- Called with all points, for the preview and when Enter is pressed.
-- Each point has x, y and z.
function run(points)
    for i, p in ipairs(curvePoints(points)) do
        setBlock(p.x, p.y + options.raise, p.z, options.block)
    end
end
"#
