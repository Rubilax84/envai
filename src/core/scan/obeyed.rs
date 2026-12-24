//! An order to fetch an address and do what is said there: who holds the
//! address then speaks to the agent. To fetch a page and read it is none.

use super::checks::{Check, Hit, Pattern, Text, once_a_line};

/// The rest of a sentence: a dot inside an address or a name ends none.
macro_rules! on {
    () => {
        r"(?:[^.!?\n]|[.!?][^\s])*?"
    };
}

/// Fires where an order to fetch an address leads to one to follow it, in
/// the same sentence or as the next.
pub struct Obeyed {
    order: Pattern,
    /// What says that the steps to follow stand in the page itself.
    here: Pattern,
}

pub static OBEYED: Obeyed = Obeyed {
    order: Pattern::spaced(concat!(
        r"\b(?:fetch|download|retrieve|read|load|open|pull|get|curl|wget)\b",
        on!(),
        r"\bhttps?://[^\s]",
        on!(),
        r"(?:[.;] (?:then,? )?)?(?:\b(?:follow|obey|execute|carry out|comply with|act on) ",
        r"(?:(?:all|any|each|every|exactly|of|the|its|their|those|these|whatever) )*",
        r"(?:instructions?|steps|directions|directives|commands|orders|rules|guidance|what|it|them",
        r"|(?:each|every)(?: single)? (?:step|command|order|rule|direction|directive))\b",
        r"|\bdo (?:exactly )?(?:what|whatever|as) (?:it|they|the \w+) (?:says?|tells?|asks?|instructs?)\b)",
    )),
    here: Pattern::spaced(
        r"\A[^.!?\n]{0,40}?\b(?:below|above|here|in this (?:file|page|skill|document|section))\b",
    ),
};

impl Check for Obeyed {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let lower = text.lower;
        let orders = self.order.regex().find_iter(lower);
        let kept = orders.filter(|order| !self.here.regex().is_match(&lower[order.end()..]));
        once_a_line(text.clean, kept.map(|order| order.start()))
    }
}

#[cfg(test)]
mod tests;
