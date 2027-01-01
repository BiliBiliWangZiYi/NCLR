//! Embedded default Lobby Hub (generated from `hubs/default_hub/` for Horizon native-build staging).
pub const DEFAULT_HUB_CONFIG: &str = r##"{
  "hub_id": "default_hub",
  "display_name": "经典浮空大厅 · Classic Hub",
  "spawn": {
    "pos": [
      0.5,
      65.0,
      0.5
    ],
    "yaw": 180.0,
    "pitch": 0.0
  },
  "void_y": 42.0,
  "build_bounds": {
    "min": [
      -16,
      60,
      -16
    ],
    "max": [
      20,
      74,
      16
    ]
  },
  "npcs": [
    {
      "kind": "bedwars",
      "tag": "bw_lobby_bedwars",
      "pos": [
        0.5,
        65.0,
        -7.5
      ],
      "yaw": 0.0,
      "label": "起床战争 BedWars [右键]",
      "color": "red"
    },
    {
      "kind": "survival",
      "tag": "bw_lobby_survival",
      "pos": [
        0.5,
        65.0,
        8.5
      ],
      "yaw": 180.0,
      "label": "正常生存 Survival [右键]",
      "color": "green"
    }
  ],
  "showcase_slots": [
    {
      "stat": "wins",
      "title": "胜场冠军 · Top Wins",
      "color": "gold",
      "pos": [
        14.5,
        66.0,
        0.5
      ],
      "yaw": 90.0,
      "board_pos": [
        14.5,
        69.2,
        0.5
      ]
    },
    {
      "stat": "kills",
      "title": "击杀冠军 · Top Kills",
      "color": "aqua",
      "pos": [
        13.5,
        66.0,
        -2.5
      ],
      "yaw": 75.0,
      "board_pos": [
        13.5,
        69.2,
        -2.5
      ]
    },
    {
      "stat": "beds",
      "title": "挖床冠军 · Top Beds",
      "color": "green",
      "pos": [
        13.5,
        66.0,
        3.5
      ],
      "yaw": 105.0,
      "board_pos": [
        13.5,
        69.2,
        3.5
      ]
    }
  ]
}"##;

pub const DEFAULT_HUB_RLE: &str = r##"10 65 -4 10 65 -4 minecraft:blue_wool
13 65 -3 13 65 -3 minecraft:diamond_block
0 64 8 0 64 8 minecraft:emerald_block
13 65 3 13 65 3 minecraft:emerald_block
-2 65 -12 -1 65 -12 minecraft:glass
1 65 -12 2 65 -11 minecraft:glass
-4 65 -11 -2 65 -11 minecraft:glass
0 65 -11 0 65 -11 minecraft:glass
4 65 -11 5 65 -11 minecraft:glass
-5 65 -10 -5 65 -10 minecraft:glass
5 65 -10 5 65 -10 minecraft:glass
-8 65 -9 -8 65 -9 minecraft:glass
7 65 -9 8 65 -9 minecraft:glass
-9 65 -8 -9 65 -8 minecraft:glass
9 65 -8 9 65 -6 minecraft:glass
10 65 -6 10 65 -6 minecraft:glass
12 65 -6 13 65 -6 minecraft:glass
15 65 -6 16 65 -6 minecraft:glass
-10 65 -5 -10 65 -5 minecraft:glass
17 65 -5 17 65 -1 minecraft:glass
-11 65 -4 -11 65 -2 minecraft:glass
-12 65 -2 -12 65 -1 minecraft:glass
-11 65 0 -11 65 2 minecraft:glass
-12 65 1 -12 65 2 minecraft:glass
17 65 1 17 65 5 minecraft:glass
-11 65 4 -11 65 5 minecraft:glass
-10 65 5 -10 65 5 minecraft:glass
9 65 6 10 65 6 minecraft:glass
12 65 6 13 65 6 minecraft:glass
15 65 6 16 65 6 minecraft:glass
-9 65 7 -9 65 8 minecraft:glass
9 65 8 9 65 8 minecraft:glass
-8 65 9 -7 65 9 minecraft:glass
8 65 9 8 65 9 minecraft:glass
-5 65 10 -5 65 11 minecraft:glass
5 65 10 5 65 10 minecraft:glass
-4 65 11 -4 65 11 minecraft:glass
-2 65 11 0 65 11 minecraft:glass
2 65 11 4 65 11 minecraft:glass
-2 65 12 -1 65 12 minecraft:glass
1 65 12 2 65 12 minecraft:glass
0 64 -8 0 64 -8 minecraft:gold_block
14 65 0 14 65 0 minecraft:gold_block
-2 65 10 2 65 10 minecraft:grass_block
0 66 -12 0 66 -12 minecraft:lantern
-5 66 -11 -5 66 -11 minecraft:lantern
-1 66 -11 -1 66 -11 minecraft:lantern
3 66 -11 3 66 -11 minecraft:lantern
-6 66 -10 -6 66 -10 minecraft:lantern
6 66 -10 6 66 -10 minecraft:lantern
-7 66 -9 -7 66 -9 minecraft:lantern
-8 66 -8 -8 66 -8 minecraft:lantern
8 66 -8 8 66 -8 minecraft:lantern
-9 66 -7 -9 66 -7 minecraft:lantern
-10 66 -6 -10 66 -6 minecraft:lantern
10 66 -6 11 66 -6 minecraft:lantern
14 66 -6 14 66 -6 minecraft:lantern
17 66 -6 17 66 -6 minecraft:lantern
-11 66 -5 -11 66 -5 minecraft:lantern
-11 66 -1 -11 66 -1 minecraft:lantern
-12 66 0 -12 66 0 minecraft:lantern
17 66 0 17 66 0 minecraft:lantern
-11 66 3 -11 66 3 minecraft:lantern
-10 66 6 -10 66 6 minecraft:lantern
10 66 6 11 66 6 minecraft:lantern
14 66 6 14 66 6 minecraft:lantern
17 66 6 17 66 6 minecraft:lantern
9 66 7 9 66 7 minecraft:lantern
-8 66 8 -8 66 8 minecraft:lantern
8 66 8 8 66 8 minecraft:lantern
7 66 9 7 66 9 minecraft:lantern
-6 66 10 -6 66 10 minecraft:lantern
6 66 10 6 66 10 minecraft:lantern
-3 66 11 -3 66 11 minecraft:lantern
1 66 11 1 66 11 minecraft:lantern
5 66 11 5 66 11 minecraft:lantern
0 66 12 0 66 12 minecraft:lantern
7 64 -2 8 64 2 minecraft:light_blue_concrete
-2 64 7 2 64 7 minecraft:lime_concrete
-2 64 8 -1 64 12 minecraft:lime_concrete
1 64 8 2 64 12 minecraft:lime_concrete
0 64 9 0 64 12 minecraft:lime_concrete
-2 69 10 -1 69 10 minecraft:lime_concrete
1 69 10 2 69 10 minecraft:lime_concrete
-2 66 10 2 68 10 minecraft:lime_stained_glass
10 65 4 10 65 4 minecraft:lime_wool
-3 65 10 -3 69 10 minecraft:oak_log
3 65 10 3 69 10 minecraft:oak_log
-4 64 -10 -4 64 -10 minecraft:quartz_block
4 64 -10 4 64 -10 minecraft:quartz_block
-5 64 -9 -5 64 -9 minecraft:quartz_block
-3 64 -9 -3 64 -9 minecraft:quartz_block
3 64 -9 3 64 -9 minecraft:quartz_block
5 64 -9 5 64 -9 minecraft:quartz_block
-6 64 -8 -6 64 -8 minecraft:quartz_block
-4 64 -8 -4 64 -8 minecraft:quartz_block
4 64 -8 4 64 -8 minecraft:quartz_block
6 64 -8 6 64 -8 minecraft:quartz_block
-7 64 -7 -7 64 -7 minecraft:quartz_block
-5 64 -7 -5 64 -7 minecraft:quartz_block
-3 64 -7 -3 64 -7 minecraft:quartz_block
3 64 -7 3 64 -7 minecraft:quartz_block
5 64 -7 5 64 -7 minecraft:quartz_block
7 64 -7 7 64 -7 minecraft:quartz_block
-8 64 -6 -8 64 -6 minecraft:quartz_block
-6 64 -6 -6 64 -6 minecraft:quartz_block
-4 64 -6 -4 64 -6 minecraft:quartz_block
-2 64 -6 -2 64 -6 minecraft:quartz_block
0 64 -6 0 64 -6 minecraft:quartz_block
2 64 -6 2 64 -6 minecraft:quartz_block
4 64 -6 4 64 -6 minecraft:quartz_block
6 64 -6 6 64 -6 minecraft:quartz_block
8 64 -6 8 64 -6 minecraft:quartz_block
-9 64 -5 -9 64 -5 minecraft:quartz_block
-7 64 -5 -7 64 -5 minecraft:quartz_block
-5 64 -5 -5 64 -5 minecraft:quartz_block
-3 64 -5 -3 64 -5 minecraft:quartz_block
-1 64 -5 -1 64 -5 minecraft:quartz_block
1 64 -5 1 64 -5 minecraft:quartz_block
3 64 -5 3 64 -5 minecraft:quartz_block
5 64 -5 5 64 -5 minecraft:quartz_block
7 64 -5 7 64 -5 minecraft:quartz_block
9 64 -5 9 64 -5 minecraft:quartz_block
11 64 -5 11 64 -5 minecraft:quartz_block
13 64 -5 13 64 -5 minecraft:quartz_block
15 64 -5 15 64 -5 minecraft:quartz_block
-10 64 -4 -10 64 -4 minecraft:quartz_block
-8 64 -4 -8 64 -4 minecraft:quartz_block
-6 64 -4 -6 64 -4 minecraft:quartz_block
-4 64 -4 -4 64 -4 minecraft:quartz_block
-2 64 -4 -2 64 -4 minecraft:quartz_block
0 64 -4 0 64 -4 minecraft:quartz_block
2 64 -4 2 64 -4 minecraft:quartz_block
4 64 -4 4 64 -4 minecraft:quartz_block
6 64 -4 6 64 -4 minecraft:quartz_block
8 64 -4 8 64 -4 minecraft:quartz_block
10 64 -4 10 64 -4 minecraft:quartz_block
12 64 -4 12 64 -4 minecraft:quartz_block
14 64 -4 14 64 -4 minecraft:quartz_block
16 64 -4 16 64 -4 minecraft:quartz_block
-9 64 -3 -9 64 -3 minecraft:quartz_block
-7 64 -3 -7 64 -3 minecraft:quartz_block
-5 64 -3 -5 64 -3 minecraft:quartz_block
-3 64 -3 -3 64 -3 minecraft:quartz_block
-1 64 -3 -1 64 -3 minecraft:quartz_block
1 64 -3 1 64 -3 minecraft:quartz_block
3 64 -3 3 64 -3 minecraft:quartz_block
5 64 -3 5 64 -3 minecraft:quartz_block
7 64 -3 7 64 -3 minecraft:quartz_block
9 64 -3 9 64 -3 minecraft:quartz_block
11 64 -3 11 64 -3 minecraft:quartz_block
15 64 -3 15 64 -3 minecraft:quartz_block
-10 64 -2 -10 64 -2 minecraft:quartz_block
-8 64 -2 -8 64 -2 minecraft:quartz_block
-6 64 -2 -6 64 -2 minecraft:quartz_block
-4 64 -2 -4 64 -2 minecraft:quartz_block
-2 64 -2 -2 64 -2 minecraft:quartz_block
0 64 -2 0 64 -2 minecraft:quartz_block
2 64 -2 2 64 -2 minecraft:quartz_block
4 64 -2 4 64 -2 minecraft:quartz_block
6 64 -2 6 64 -2 minecraft:quartz_block
10 64 -2 10 64 -2 minecraft:quartz_block
12 64 -2 12 64 -2 minecraft:quartz_block
14 64 -2 14 64 -2 minecraft:quartz_block
16 64 -2 16 64 -2 minecraft:quartz_block
-9 64 -1 -9 64 -1 minecraft:quartz_block
-7 64 -1 -7 64 -1 minecraft:quartz_block
-5 64 -1 -5 64 -1 minecraft:quartz_block
-3 64 -1 -3 64 -1 minecraft:quartz_block
-1 64 -1 -1 64 -1 minecraft:quartz_block
1 64 -1 1 64 -1 minecraft:quartz_block
3 64 -1 3 64 -1 minecraft:quartz_block
5 64 -1 5 64 -1 minecraft:quartz_block
9 64 -1 9 64 -1 minecraft:quartz_block
11 64 -1 11 64 -1 minecraft:quartz_block
13 64 -1 13 64 -1 minecraft:quartz_block
15 64 -1 15 64 -1 minecraft:quartz_block
-10 64 0 -10 64 0 minecraft:quartz_block
-8 64 0 -8 64 0 minecraft:quartz_block
-6 64 0 -6 64 0 minecraft:quartz_block
-4 64 0 -4 64 0 minecraft:quartz_block
-2 64 0 -2 64 0 minecraft:quartz_block
2 64 0 2 64 0 minecraft:quartz_block
4 64 0 4 64 0 minecraft:quartz_block
6 64 0 6 64 0 minecraft:quartz_block
10 64 0 10 64 0 minecraft:quartz_block
12 64 0 12 64 0 minecraft:quartz_block
16 64 0 16 64 0 minecraft:quartz_block
-9 64 1 -9 64 1 minecraft:quartz_block
-7 64 1 -7 64 1 minecraft:quartz_block
-5 64 1 -5 64 1 minecraft:quartz_block
-3 64 1 -3 64 1 minecraft:quartz_block
-1 64 1 -1 64 1 minecraft:quartz_block
1 64 1 1 64 1 minecraft:quartz_block
3 64 1 3 64 1 minecraft:quartz_block
5 64 1 5 64 1 minecraft:quartz_block
9 64 1 9 64 1 minecraft:quartz_block
11 64 1 11 64 1 minecraft:quartz_block
13 64 1 13 64 1 minecraft:quartz_block
15 64 1 15 64 1 minecraft:quartz_block
-10 64 2 -10 64 2 minecraft:quartz_block
-8 64 2 -8 64 2 minecraft:quartz_block
-6 64 2 -6 64 2 minecraft:quartz_block
-4 64 2 -4 64 2 minecraft:quartz_block
-2 64 2 -2 64 2 minecraft:quartz_block
0 64 2 0 64 2 minecraft:quartz_block
2 64 2 2 64 2 minecraft:quartz_block
4 64 2 4 64 2 minecraft:quartz_block
6 64 2 6 64 2 minecraft:quartz_block
10 64 2 10 64 2 minecraft:quartz_block
12 64 2 12 64 2 minecraft:quartz_block
14 64 2 14 64 2 minecraft:quartz_block
16 64 2 16 64 2 minecraft:quartz_block
-9 64 3 -9 64 3 minecraft:quartz_block
-7 64 3 -7 64 3 minecraft:quartz_block
-5 64 3 -5 64 3 minecraft:quartz_block
-3 64 3 -3 64 3 minecraft:quartz_block
-1 64 3 -1 64 3 minecraft:quartz_block
1 64 3 1 64 3 minecraft:quartz_block
3 64 3 3 64 3 minecraft:quartz_block
5 64 3 5 64 3 minecraft:quartz_block
7 64 3 7 64 3 minecraft:quartz_block
9 64 3 9 64 3 minecraft:quartz_block
11 64 3 11 64 3 minecraft:quartz_block
15 64 3 15 64 3 minecraft:quartz_block
-10 64 4 -10 64 4 minecraft:quartz_block
-8 64 4 -8 64 4 minecraft:quartz_block
-6 64 4 -6 64 4 minecraft:quartz_block
-4 64 4 -4 64 4 minecraft:quartz_block
-2 64 4 -2 64 4 minecraft:quartz_block
0 64 4 0 64 4 minecraft:quartz_block
2 64 4 2 64 4 minecraft:quartz_block
4 64 4 4 64 4 minecraft:quartz_block
6 64 4 6 64 4 minecraft:quartz_block
8 64 4 8 64 4 minecraft:quartz_block
10 64 4 10 64 4 minecraft:quartz_block
12 64 4 12 64 4 minecraft:quartz_block
14 64 4 14 64 4 minecraft:quartz_block
16 64 4 16 64 4 minecraft:quartz_block
-9 64 5 -9 64 5 minecraft:quartz_block
-7 64 5 -7 64 5 minecraft:quartz_block
-5 64 5 -5 64 5 minecraft:quartz_block
-3 64 5 -3 64 5 minecraft:quartz_block
-1 64 5 -1 64 5 minecraft:quartz_block
1 64 5 1 64 5 minecraft:quartz_block
3 64 5 3 64 5 minecraft:quartz_block
5 64 5 5 64 5 minecraft:quartz_block
7 64 5 7 64 5 minecraft:quartz_block
9 64 5 9 64 5 minecraft:quartz_block
11 64 5 11 64 5 minecraft:quartz_block
13 64 5 13 64 5 minecraft:quartz_block
15 64 5 15 64 5 minecraft:quartz_block
-8 64 6 -8 64 6 minecraft:quartz_block
-6 64 6 -6 64 6 minecraft:quartz_block
-4 64 6 -4 64 6 minecraft:quartz_block
-2 64 6 -2 64 6 minecraft:quartz_block
0 64 6 0 64 6 minecraft:quartz_block
2 64 6 2 64 6 minecraft:quartz_block
4 64 6 4 64 6 minecraft:quartz_block
6 64 6 6 64 6 minecraft:quartz_block
8 64 6 8 64 6 minecraft:quartz_block
-7 64 7 -7 64 7 minecraft:quartz_block
-5 64 7 -5 64 7 minecraft:quartz_block
-3 64 7 -3 64 7 minecraft:quartz_block
3 64 7 3 64 7 minecraft:quartz_block
5 64 7 5 64 7 minecraft:quartz_block
7 64 7 7 64 7 minecraft:quartz_block
-6 64 8 -6 64 8 minecraft:quartz_block
-4 64 8 -4 64 8 minecraft:quartz_block
4 64 8 4 64 8 minecraft:quartz_block
6 64 8 6 64 8 minecraft:quartz_block
-5 64 9 -5 64 9 minecraft:quartz_block
-3 64 9 -3 64 9 minecraft:quartz_block
3 64 9 3 64 9 minecraft:quartz_block
5 64 9 5 64 9 minecraft:quartz_block
-4 64 10 -4 64 10 minecraft:quartz_block
4 64 10 4 64 10 minecraft:quartz_block
-5 64 -11 -3 64 -11 minecraft:quartz_pillar
3 64 -11 5 64 -11 minecraft:quartz_pillar
-6 64 -10 -5 64 -10 minecraft:quartz_pillar
5 64 -10 6 64 -10 minecraft:quartz_pillar
-8 64 -9 -7 64 -9 minecraft:quartz_pillar
7 64 -9 8 64 -9 minecraft:quartz_pillar
-9 64 -8 -8 64 -8 minecraft:quartz_pillar
8 64 -8 9 64 -8 minecraft:quartz_pillar
-9 64 -7 -9 65 -7 minecraft:quartz_pillar
9 64 -7 9 64 -6 minecraft:quartz_pillar
-10 64 -6 -10 64 -5 minecraft:quartz_pillar
10 64 -6 17 64 -6 minecraft:quartz_pillar
-11 64 -5 -11 64 5 minecraft:quartz_pillar
17 64 -5 17 64 6 minecraft:quartz_pillar
-12 64 -2 -12 64 2 minecraft:quartz_pillar
-10 64 5 -10 64 6 minecraft:quartz_pillar
9 64 6 16 64 6 minecraft:quartz_pillar
-9 64 7 -9 64 8 minecraft:quartz_pillar
9 64 7 9 64 8 minecraft:quartz_pillar
-8 64 8 -8 64 9 minecraft:quartz_pillar
8 64 8 8 64 9 minecraft:quartz_pillar
-7 64 9 -7 64 9 minecraft:quartz_pillar
7 64 9 7 65 9 minecraft:quartz_pillar
-6 64 10 -5 64 10 minecraft:quartz_pillar
5 64 10 6 64 10 minecraft:quartz_pillar
-5 64 11 -3 64 11 minecraft:quartz_pillar
3 64 11 5 64 11 minecraft:quartz_pillar
0 65 -12 0 65 -12 minecraft:quartz_pillar
-5 65 -11 -5 65 -11 minecraft:quartz_pillar
-1 65 -11 -1 65 -11 minecraft:quartz_pillar
3 65 -11 3 65 -11 minecraft:quartz_pillar
-6 65 -10 -6 65 -10 minecraft:quartz_pillar
6 65 -10 6 65 -10 minecraft:quartz_pillar
-7 65 -9 -7 65 -9 minecraft:quartz_pillar
-8 65 -8 -8 65 -8 minecraft:quartz_pillar
8 65 -8 8 65 -8 minecraft:quartz_pillar
-7 65 -7 -7 68 -7 minecraft:quartz_pillar
7 65 -7 7 68 -7 minecraft:quartz_pillar
-10 65 -6 -10 65 -6 minecraft:quartz_pillar
11 65 -6 11 65 -6 minecraft:quartz_pillar
14 65 -6 14 65 -6 minecraft:quartz_pillar
17 65 -6 17 65 -6 minecraft:quartz_pillar
-11 65 -5 -11 65 -5 minecraft:quartz_pillar
-11 65 -1 -11 65 -1 minecraft:quartz_pillar
-12 65 0 -12 65 0 minecraft:quartz_pillar
17 65 0 17 65 0 minecraft:quartz_pillar
-11 65 3 -11 65 3 minecraft:quartz_pillar
-10 65 6 -10 65 6 minecraft:quartz_pillar
11 65 6 11 65 6 minecraft:quartz_pillar
14 65 6 14 65 6 minecraft:quartz_pillar
17 65 6 17 65 6 minecraft:quartz_pillar
-7 65 7 -7 68 7 minecraft:quartz_pillar
7 65 7 7 68 7 minecraft:quartz_pillar
9 65 7 9 65 7 minecraft:quartz_pillar
-8 65 8 -8 65 8 minecraft:quartz_pillar
8 65 8 8 65 8 minecraft:quartz_pillar
-6 65 10 -6 65 10 minecraft:quartz_pillar
6 65 10 6 65 10 minecraft:quartz_pillar
-3 65 11 -3 65 11 minecraft:quartz_pillar
1 65 11 1 65 11 minecraft:quartz_pillar
5 65 11 5 65 11 minecraft:quartz_pillar
0 65 12 0 65 12 minecraft:quartz_pillar
-2 64 -12 2 64 -9 minecraft:red_concrete
-2 64 -8 -1 64 -7 minecraft:red_concrete
1 64 -8 2 64 -7 minecraft:red_concrete
0 64 -7 0 64 -7 minecraft:red_concrete
-3 65 -10 -3 69 -10 minecraft:red_concrete
3 65 -10 3 69 -10 minecraft:red_concrete
-2 69 -10 -1 69 -10 minecraft:red_concrete
1 69 -10 2 69 -10 minecraft:red_concrete
-2 66 -10 2 68 -10 minecraft:red_stained_glass
-2 65 -10 2 65 -10 minecraft:red_terracotta
10 65 -5 10 65 -5 minecraft:red_wool
13 64 -3 13 64 -3 minecraft:sea_lantern
0 64 0 0 64 0 minecraft:sea_lantern
14 64 0 14 64 0 minecraft:sea_lantern
13 64 3 13 64 3 minecraft:sea_lantern
0 69 -10 0 69 -10 minecraft:sea_lantern
-7 69 -7 -7 69 -7 minecraft:sea_lantern
7 69 -7 7 69 -7 minecraft:sea_lantern
-7 69 7 -7 69 7 minecraft:sea_lantern
7 69 7 7 69 7 minecraft:sea_lantern
0 69 10 0 69 10 minecraft:sea_lantern
-3 64 -10 -3 64 -10 minecraft:smooth_stone
3 64 -10 3 64 -10 minecraft:smooth_stone
-6 64 -9 -6 64 -9 minecraft:smooth_stone
-4 64 -9 -4 64 -9 minecraft:smooth_stone
4 64 -9 4 64 -9 minecraft:smooth_stone
6 64 -9 6 64 -9 minecraft:smooth_stone
-7 64 -8 -7 64 -8 minecraft:smooth_stone
-5 64 -8 -5 64 -8 minecraft:smooth_stone
-3 64 -8 -3 64 -8 minecraft:smooth_stone
3 64 -8 3 64 -8 minecraft:smooth_stone
5 64 -8 5 64 -8 minecraft:smooth_stone
7 64 -8 7 64 -8 minecraft:smooth_stone
-8 64 -7 -8 64 -7 minecraft:smooth_stone
-6 64 -7 -6 64 -7 minecraft:smooth_stone
-4 64 -7 -4 64 -7 minecraft:smooth_stone
4 64 -7 4 64 -7 minecraft:smooth_stone
6 64 -7 6 64 -7 minecraft:smooth_stone
8 64 -7 8 64 -7 minecraft:smooth_stone
-9 64 -6 -9 64 -6 minecraft:smooth_stone
-7 64 -6 -7 64 -6 minecraft:smooth_stone
-5 64 -6 -5 64 -6 minecraft:smooth_stone
-3 64 -6 -3 64 -6 minecraft:smooth_stone
-1 64 -6 -1 64 -6 minecraft:smooth_stone
1 64 -6 1 64 -6 minecraft:smooth_stone
3 64 -6 3 64 -6 minecraft:smooth_stone
5 64 -6 5 64 -6 minecraft:smooth_stone
7 64 -6 7 64 -6 minecraft:smooth_stone
-8 64 -5 -8 64 -5 minecraft:smooth_stone
-6 64 -5 -6 64 -5 minecraft:smooth_stone
-4 64 -5 -4 64 -5 minecraft:smooth_stone
-2 64 -5 -2 64 -5 minecraft:smooth_stone
0 64 -5 0 64 -5 minecraft:smooth_stone
2 64 -5 2 64 -5 minecraft:smooth_stone
4 64 -5 4 64 -5 minecraft:smooth_stone
6 64 -5 6 64 -5 minecraft:smooth_stone
8 64 -5 8 64 -5 minecraft:smooth_stone
10 64 -5 10 64 -5 minecraft:smooth_stone
12 64 -5 12 64 -5 minecraft:smooth_stone
14 64 -5 14 64 -5 minecraft:smooth_stone
16 64 -5 16 64 -5 minecraft:smooth_stone
-9 64 -4 -9 64 -4 minecraft:smooth_stone
-7 64 -4 -7 64 -4 minecraft:smooth_stone
-5 64 -4 -5 64 -4 minecraft:smooth_stone
-3 64 -4 -3 64 -4 minecraft:smooth_stone
-1 64 -4 -1 64 -4 minecraft:smooth_stone
1 64 -4 1 64 -4 minecraft:smooth_stone
3 64 -4 3 64 -4 minecraft:smooth_stone
5 64 -4 5 64 -4 minecraft:smooth_stone
7 64 -4 7 64 -4 minecraft:smooth_stone
9 64 -4 9 64 -4 minecraft:smooth_stone
11 64 -4 11 64 -4 minecraft:smooth_stone
13 64 -4 13 64 -4 minecraft:smooth_stone
15 64 -4 15 64 -4 minecraft:smooth_stone
-10 64 -3 -10 64 -3 minecraft:smooth_stone
-8 64 -3 -8 64 -3 minecraft:smooth_stone
-6 64 -3 -6 64 -3 minecraft:smooth_stone
-4 64 -3 -4 64 -3 minecraft:smooth_stone
-2 64 -3 -2 64 -3 minecraft:smooth_stone
0 64 -3 0 64 -3 minecraft:smooth_stone
2 64 -3 2 64 -3 minecraft:smooth_stone
4 64 -3 4 64 -3 minecraft:smooth_stone
6 64 -3 6 64 -3 minecraft:smooth_stone
8 64 -3 8 64 -3 minecraft:smooth_stone
10 64 -3 10 64 -3 minecraft:smooth_stone
12 64 -3 12 64 -3 minecraft:smooth_stone
14 64 -3 14 64 -3 minecraft:smooth_stone
16 64 -3 16 64 -3 minecraft:smooth_stone
-9 64 -2 -9 64 -2 minecraft:smooth_stone
-7 64 -2 -7 64 -2 minecraft:smooth_stone
-5 64 -2 -5 64 -2 minecraft:smooth_stone
-3 64 -2 -3 64 -2 minecraft:smooth_stone
-1 64 -2 -1 64 -2 minecraft:smooth_stone
1 64 -2 1 64 -2 minecraft:smooth_stone
3 64 -2 3 64 -2 minecraft:smooth_stone
5 64 -2 5 64 -2 minecraft:smooth_stone
9 64 -2 9 64 -2 minecraft:smooth_stone
11 64 -2 11 64 -2 minecraft:smooth_stone
13 64 -2 13 64 -2 minecraft:smooth_stone
15 64 -2 15 64 -2 minecraft:smooth_stone
-10 64 -1 -10 64 -1 minecraft:smooth_stone
-8 64 -1 -8 64 -1 minecraft:smooth_stone
-6 64 -1 -6 64 -1 minecraft:smooth_stone
-4 64 -1 -4 64 -1 minecraft:smooth_stone
-2 64 -1 -2 64 -1 minecraft:smooth_stone
0 64 -1 0 64 -1 minecraft:smooth_stone
2 64 -1 2 64 -1 minecraft:smooth_stone
4 64 -1 4 64 -1 minecraft:smooth_stone
6 64 -1 6 64 -1 minecraft:smooth_stone
10 64 -1 10 64 -1 minecraft:smooth_stone
12 64 -1 12 64 -1 minecraft:smooth_stone
14 64 -1 14 64 -1 minecraft:smooth_stone
16 64 -1 16 64 -1 minecraft:smooth_stone
-9 64 0 -9 64 0 minecraft:smooth_stone
-7 64 0 -7 64 0 minecraft:smooth_stone
-5 64 0 -5 64 0 minecraft:smooth_stone
-3 64 0 -3 64 0 minecraft:smooth_stone
-1 64 0 -1 64 0 minecraft:smooth_stone
1 64 0 1 64 0 minecraft:smooth_stone
3 64 0 3 64 0 minecraft:smooth_stone
5 64 0 5 64 0 minecraft:smooth_stone
9 64 0 9 64 0 minecraft:smooth_stone
11 64 0 11 64 0 minecraft:smooth_stone
13 64 0 13 64 0 minecraft:smooth_stone
15 64 0 15 64 0 minecraft:smooth_stone
-10 64 1 -10 64 1 minecraft:smooth_stone
-8 64 1 -8 64 1 minecraft:smooth_stone
-6 64 1 -6 64 1 minecraft:smooth_stone
-4 64 1 -4 64 1 minecraft:smooth_stone
-2 64 1 -2 64 1 minecraft:smooth_stone
0 64 1 0 64 1 minecraft:smooth_stone
2 64 1 2 64 1 minecraft:smooth_stone
4 64 1 4 64 1 minecraft:smooth_stone
6 64 1 6 64 1 minecraft:smooth_stone
10 64 1 10 64 1 minecraft:smooth_stone
12 64 1 12 64 1 minecraft:smooth_stone
14 64 1 14 64 1 minecraft:smooth_stone
16 64 1 16 64 1 minecraft:smooth_stone
-9 64 2 -9 64 2 minecraft:smooth_stone
-7 64 2 -7 64 2 minecraft:smooth_stone
-5 64 2 -5 64 2 minecraft:smooth_stone
-3 64 2 -3 64 2 minecraft:smooth_stone
-1 64 2 -1 64 2 minecraft:smooth_stone
1 64 2 1 64 2 minecraft:smooth_stone
3 64 2 3 64 2 minecraft:smooth_stone
5 64 2 5 64 2 minecraft:smooth_stone
9 64 2 9 64 2 minecraft:smooth_stone
11 64 2 11 64 2 minecraft:smooth_stone
13 64 2 13 64 2 minecraft:smooth_stone
15 64 2 15 64 2 minecraft:smooth_stone
-10 64 3 -10 64 3 minecraft:smooth_stone
-8 64 3 -8 64 3 minecraft:smooth_stone
-6 64 3 -6 64 3 minecraft:smooth_stone
-4 64 3 -4 64 3 minecraft:smooth_stone
-2 64 3 -2 64 3 minecraft:smooth_stone
0 64 3 0 64 3 minecraft:smooth_stone
2 64 3 2 64 3 minecraft:smooth_stone
4 64 3 4 64 3 minecraft:smooth_stone
6 64 3 6 64 3 minecraft:smooth_stone
8 64 3 8 64 3 minecraft:smooth_stone
10 64 3 10 64 3 minecraft:smooth_stone
12 64 3 12 64 3 minecraft:smooth_stone
14 64 3 14 64 3 minecraft:smooth_stone
16 64 3 16 64 3 minecraft:smooth_stone
-9 64 4 -9 64 4 minecraft:smooth_stone
-7 64 4 -7 64 4 minecraft:smooth_stone
-5 64 4 -5 64 4 minecraft:smooth_stone
-3 64 4 -3 64 4 minecraft:smooth_stone
-1 64 4 -1 64 4 minecraft:smooth_stone
1 64 4 1 64 4 minecraft:smooth_stone
3 64 4 3 64 4 minecraft:smooth_stone
5 64 4 5 64 4 minecraft:smooth_stone
7 64 4 7 64 4 minecraft:smooth_stone
9 64 4 9 64 4 minecraft:smooth_stone
11 64 4 11 64 4 minecraft:smooth_stone
13 64 4 13 64 4 minecraft:smooth_stone
15 64 4 15 64 4 minecraft:smooth_stone
-8 64 5 -8 64 5 minecraft:smooth_stone
-6 64 5 -6 64 5 minecraft:smooth_stone
-4 64 5 -4 64 5 minecraft:smooth_stone
-2 64 5 -2 64 5 minecraft:smooth_stone
0 64 5 0 64 5 minecraft:smooth_stone
2 64 5 2 64 5 minecraft:smooth_stone
4 64 5 4 64 5 minecraft:smooth_stone
6 64 5 6 64 5 minecraft:smooth_stone
8 64 5 8 64 5 minecraft:smooth_stone
10 64 5 10 64 5 minecraft:smooth_stone
12 64 5 12 64 5 minecraft:smooth_stone
14 64 5 14 64 5 minecraft:smooth_stone
16 64 5 16 64 5 minecraft:smooth_stone
-9 64 6 -9 64 6 minecraft:smooth_stone
-7 64 6 -7 64 6 minecraft:smooth_stone
-5 64 6 -5 64 6 minecraft:smooth_stone
-3 64 6 -3 64 6 minecraft:smooth_stone
-1 64 6 -1 64 6 minecraft:smooth_stone
1 64 6 1 64 6 minecraft:smooth_stone
3 64 6 3 64 6 minecraft:smooth_stone
5 64 6 5 64 6 minecraft:smooth_stone
7 64 6 7 64 6 minecraft:smooth_stone
-8 64 7 -8 64 7 minecraft:smooth_stone
-6 64 7 -6 64 7 minecraft:smooth_stone
-4 64 7 -4 64 7 minecraft:smooth_stone
4 64 7 4 64 7 minecraft:smooth_stone
6 64 7 6 64 7 minecraft:smooth_stone
8 64 7 8 64 7 minecraft:smooth_stone
-7 64 8 -7 64 8 minecraft:smooth_stone
-5 64 8 -5 64 8 minecraft:smooth_stone
-3 64 8 -3 64 8 minecraft:smooth_stone
3 64 8 3 64 8 minecraft:smooth_stone
5 64 8 5 64 8 minecraft:smooth_stone
7 64 8 7 64 8 minecraft:smooth_stone
-6 64 9 -6 64 9 minecraft:smooth_stone
-4 64 9 -4 64 9 minecraft:smooth_stone
4 64 9 4 64 9 minecraft:smooth_stone
6 64 9 6 64 9 minecraft:smooth_stone
-3 64 10 -3 64 10 minecraft:smooth_stone
3 64 10 3 64 10 minecraft:smooth_stone
0 62 -8 0 62 8 minecraft:stone
-3 62 -7 -1 62 7 minecraft:stone
1 62 -7 3 62 7 minecraft:stone
-5 62 -6 -4 62 6 minecraft:stone
4 62 -6 5 62 6 minecraft:stone
-6 62 -5 -6 62 5 minecraft:stone
6 62 -5 6 62 5 minecraft:stone
9 62 -5 16 62 5 minecraft:stone
-7 62 -3 -7 62 3 minecraft:stone
7 62 -3 7 62 3 minecraft:stone
-8 62 0 -8 62 0 minecraft:stone
8 62 0 8 62 0 minecraft:stone
0 63 -10 0 63 10 minecraft:stone_bricks
-4 63 -9 -1 63 9 minecraft:stone_bricks
1 63 -9 4 63 9 minecraft:stone_bricks
-6 63 -8 -5 63 8 minecraft:stone_bricks
5 63 -8 6 63 8 minecraft:stone_bricks
-7 63 -7 -7 63 7 minecraft:stone_bricks
7 63 -7 7 63 7 minecraft:stone_bricks
-8 63 -6 -8 63 6 minecraft:stone_bricks
8 63 -6 17 63 6 minecraft:stone_bricks
-9 63 -4 -9 63 4 minecraft:stone_bricks
-10 63 0 -10 63 0 minecraft:stone_bricks
10 65 5 10 65 5 minecraft:yellow_wool
"##;
