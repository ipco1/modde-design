//! The system guides (DR9.4): templates whose cards are step cards with a front and a back.

use super::build::{BoardBuilder, Role};
use crate::ids::GuideId;
use crate::kinds::guide::{DEFAULT_COLUMNS, STEP_GAP, STEP_SIZE};
use crate::kinds::{GuideStep, StepBack, StepFront};
use crate::math::v2;
use crate::model::ItemKind;
use crate::templates::TemplateContent;

/// The guide's id inside the template; applying the template gives it a fresh one.
const GUIDE: GuideId = GuideId(1);
/// Top of the first row of steps, under the heading (world units).
const STEPS_TOP: f32 = 96.0;

/// One step of the three-act guide: the front's title and subtitle, then the back.
struct Step {
    title: &'static str,
    subtitle: &'static str,
    back: [&'static str; 6],
}

const THREE_ACTS: [Step; 5] = [
    Step {
        title: "Setup",
        subtitle: "Who, where, and what they want",
        back: [
            "The audience needs a person to follow and a normal to lose.",
            "Show the hero doing something that tells us who they are. End with what they want.",
            "What does a normal day look like? What would they never do?",
            "\"Anna is a courier. She delivers letters.\"",
            "\"Anna delivers a letter nobody signed for, and keeps the tip she wasn't given.\"",
            "Write the first scene in five sentences.",
        ],
    },
    Step {
        title: "Inciting incident",
        subtitle: "The event that starts the story",
        back: [
            "Without it, nothing has to change.",
            "Something happens to the hero that they can't ignore. It asks a question the ending answers.",
            "What can't they walk away from? What question does it raise?",
            "\"A storm starts.\"",
            "\"The letter is addressed to her, and it is dated 1921.\"",
            "Write the question your ending will answer.",
        ],
    },
    Step {
        title: "Confrontation",
        subtitle: "It gets harder",
        back: [
            "Stories live on trouble. Each try should cost more than the last.",
            "Three tries, each failing in a new way. Halfway through, the hero learns something that changes the goal.",
            "What does the hero try first? What do they learn at the midpoint?",
            "\"She looks around the house.\"",
            "\"She reads the letter aloud and every door in the house locks.\"",
            "List three tries and what each one costs.",
        ],
    },
    Step {
        title: "Climax",
        subtitle: "The hardest choice",
        back: [
            "The ending lands only if the hero chooses it.",
            "Put the want and the need against each other, and make the hero pick one.",
            "What must they give up? What did the story teach them to do here?",
            "\"The ghost disappears.\"",
            "\"She burns the letter she came to deliver.\"",
            "Write the choice in one sentence.",
        ],
    },
    Step {
        title: "Resolution",
        subtitle: "The new normal",
        back: [
            "The audience wants to see what the choice changed.",
            "Mirror the first scene, changed by the story.",
            "What is different now? What stayed the same?",
            "\"And they lived happily ever after.\"",
            "\"She delivers letters again, and reads every address twice.\"",
            "Rewrite the first scene as the last one.",
        ],
    },
];

pub fn three_act_story() -> TemplateContent {
    let name = "Three-act story";
    let mut board = BoardBuilder::new(1, name);
    board.heading(name, 0.0, STEP_SIZE.x * 2.0);
    let columns = DEFAULT_COLUMNS as usize;
    for (index, step) in THREE_ACTS.iter().enumerate() {
        let [why, how, questions, weak_example, strong_example, exercise] = step.back.map(str::to_owned);
        let kind = ItemKind::GuideStep(GuideStep {
            guide: GUIDE,
            guide_name: name.to_owned(),
            number: index as u32 + 1,
            front: StepFront { title: step.title.into(), subtitle: step.subtitle.into(), ..Default::default() },
            back: StepBack { why, how, questions, weak_example, strong_example, exercise },
            is_done: false,
            is_flipped: false,
        });
        let column = (index % columns) as f32;
        let row = (index / columns) as f32;
        let top_left = v2(column * (STEP_SIZE.x + STEP_GAP), STEPS_TOP + row * (STEP_SIZE.y + STEP_GAP));
        board.loose(kind, top_left + STEP_SIZE * 0.5, STEP_SIZE, Role::Structure);
    }
    TemplateContent { boards: vec![board.finish()], ..Default::default() }
}
