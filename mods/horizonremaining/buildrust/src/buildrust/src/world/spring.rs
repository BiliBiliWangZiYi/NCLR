//! The eternal spring (`SpringPopulate`, Direwolf20 3.x): a spring on the bedrock floor, and a
//! column of water bored up to the first air. `spring` decides the writes and returns them; the glue sets the blocks.

use crate::oil::populate::{Kind, Place, Rolls, Terrain, TOP};
use rekkit_core::grid::BlockPos;

const SPRING: &str = "buildrust:eternal_spring";
const WATER: &str = "minecraft:water";

/// The spring and its water column for the chunk whose corner block is (`chunk_x`, `chunk_z`).
pub fn spring<T: Terrain, R: Rolls>(
    terrain: &T,
    rolls: &mut R,
    chunk_x: i32,
    chunk_z: i32,
) -> Vec<Place> {
    // That only 2.5 percent of chunks get one (`nextFloat() > 0.025F`) is in the placed feature.
    if terrain.biome_at(chunk_x, chunk_z).left_out() {
        return Vec::new();
    }
    let x = chunk_x + rolls.next_int(16);
    let z = chunk_z + rolls.next_int(16);
    let bottom = terrain.bottom();
    let at = |y: i32| BlockPos::new(x, y, z);

    // The spring goes on the first bedrock of the lowest five blocks, one block above it.
    for i in bottom..bottom + 5 {
        if terrain.kind_at(at(i)) != Kind::Bedrock {
            continue;
        }
        let mut places = vec![Place {
            at: at(i + 1),
            block: SPRING,
        }];
        // Bore up from two above the spring to the world height less 10 (`j < world.P() - 10`).
        for j in i + 2..TOP - 10 {
            let here = at(j);
            if bored(terrain, here) {
                places.push(Place {
                    at: here,
                    block: WATER,
                });
            } else {
                // The bore stops at the first block it cannot pass; a cave or the open air gets a last block of water.
                if terrain.kind_at(here) == Kind::Air {
                    places.push(Place {
                        at: here,
                        block: WATER,
                    });
                }
                break;
            }
        }
        return places;
    }
    Vec::new()
}

/// Whether the bore turns `at` to water (`boreToSurface`).
fn bored<T: Terrain>(terrain: &T, at: BlockPos) -> bool {
    matches!(terrain.kind_at(at), Kind::Bore | Kind::Soft)
}
