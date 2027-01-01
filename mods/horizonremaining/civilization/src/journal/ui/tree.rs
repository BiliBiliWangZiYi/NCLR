//! A skill is a collection of visible methods. Follow an arrow to the
//! particular method that explains it, even when a skill has many variants.
use super::*;

mod draw;
mod layout;
mod overview;
pub(super) use overview::Map;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Tree {
    nodes: Vec<Node>,
    links: Vec<Link>,
    lines: Vec<layout::Line>,
}

struct Node {
    skill: Skill,
    routes: Vec<usize>,
    learned: usize,
}

#[derive(Clone, Copy)]
struct Link {
    // Indices into this snapshot's guides, not into the unfiltered catalog.
    from: usize,
    to: usize,
    reason: &'static str,
}

impl Tree {
    // Rebuild only when the evidence changes. No layout or input code decides
    // which skills are visible or whether two methods have a relationship.
    pub(super) fn new(guides: &[Guide]) -> Self {
        let mut tree = Self::default();
        for skill in Skill::ALL {
            let mut routes: Vec<_> = (0..guides.len())
                .filter(|&i| guides[i].skill == Some(skill))
                .collect();
            if routes.is_empty() {
                continue;
            }
            routes.sort_by_key(|&i| (!guides[i].done, !guides[i].ready));
            let learned = routes.partition_point(|&i| guides[i].done);
            tree.nodes.push(Node {
                skill,
                routes,
                learned,
            });
        }
        // One arrow per pair. Prefer a proven destination over a question
        // and a ready question over an early lead.
        for src in tree.nodes.iter().filter(|n| n.learned > 0) {
            for dst in &tree.nodes {
                if let Some(link) = dst.routes.iter().find_map(|&to| {
                    src.routes[..src.learned].iter().find_map(|&from| {
                        let reason = guides[from].contributes_to(guides[to])?;
                        Some(Link { from, to, reason })
                    })
                }) {
                    tree.links.push(link);
                }
            }
        }
        tree.lines = layout::overlay(guides, &tree.links);
        tree
    }

    pub(super) fn skills(&self) -> impl Iterator<Item = Skill> + '_ {
        self.nodes.iter().map(|n| n.skill)
    }

    pub(super) fn known(&self, skill: Skill) -> bool {
        self.get(skill).is_some()
    }

    fn get(&self, skill: Skill) -> Option<&Node> {
        self.nodes.iter().find(|n| n.skill == skill)
    }

    fn mastered(&self) -> impl Iterator<Item = Skill> + '_ {
        self.nodes.iter().filter(|n| n.learned > 0).map(|n| n.skill)
    }

    pub(super) fn discoveries(&self, next: &Self) -> Vec<Skill> {
        next.mastered()
            .filter(|&s| self.get(s).is_none_or(|n| n.learned == 0))
            .collect()
    }
}

impl Journal {
    pub(super) fn nodes(&self) -> Vec<Skill> {
        self.tree.skills().collect()
    }

    pub(super) fn first_node(&self) -> Option<Skill> {
        // Start on a skill with a next step, or the player's first entry.
        self.tree
            .links
            .iter()
            .find(|l| !self.guides[l.to].done)
            .or_else(|| self.tree.links.first())
            .and_then(|l| self.guides[l.from].skill)
            .or_else(|| self.tree.mastered().next())
            .or_else(|| self.tree.nodes.first().map(|n| n.skill))
    }

    pub(super) fn routes(&self) -> &[usize] {
        self.nav
            .node
            .and_then(|s| self.tree.get(s))
            .map_or(&[], |n| n.routes.as_slice())
    }

    pub(super) fn trace(&mut self, i: usize) {
        let Some(skill) = self.guides.get(i).and_then(|g| g.skill) else {
            return;
        };
        if self.nav.node != Some(skill) {
            self.remember();
        }
        self.nav.overview = false;
        self.nav.node = Some(skill);
        self.nav.route = self.routes().iter().position(|&id| id == i).unwrap_or(0);
    }
}
