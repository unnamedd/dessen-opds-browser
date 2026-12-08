use opds::words::Fact;
use xpui::LabeledContent;
use xpui::prelude::*;

use crate::screens::Msg;

/// A book's facts, one a line: the label, and its value against the right
/// edge.
pub struct Facts<'a> {
    pub facts: &'a [Fact],
}

impl View for Facts<'_> {
    type Message = Msg;

    fn body(self) -> impl Element<Msg> {
        VStack::new(4).extend(
            self.facts
                .iter()
                .map(|fact| LabeledContent::new(fact.label, fact.value.as_str())),
        )
    }
}
