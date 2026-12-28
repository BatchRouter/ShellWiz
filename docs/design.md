# How a page is made

These rules are for anyone who adds a page to Settings or a panel to the taskbar. The controls and colors come from [wiz-ui](https://github.com/BatchRouter/DesignWiz/tree/dev/crates/wiz-ui), so most of them are followed by using it.

![The Notifications page in the dark and in the light look](assets/design-page.png)

## Start from an existing page

A page is one file in `src/pages` and one entry in the list in `src/pages.rs`. This one is complete:

```rust
//! The sound on the full hour.
use super::Shown;
use crate::center;
use eframe::egui::Ui;
use wiz_ui::settings::settings_card;

pub const PAGE: super::Page = super::Page {
    id: "chimes",
    title: "Chimes",
    words: "bell sound hour ring",
    rows: &["Ring every hour"],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    let options = &mut shown.model.appearance;
    settings_card(ui, "Hours", None, |ui| {
        center::row(ui, "Ring every hour", "Not between 22:00 and 7:00.", |ui| {
            center::switch(ui, &mut options.chimes, "Ring every hour");
        });
    });
}
```

`words` and `rows` are what search looks through. Write every word there that somebody might type, also the names other systems use.

## Layout

- Group options in cards with `settings_card`. The shared control follows **Show settings borders** and leaves space between groups. Give each card a short title and one subject. Put what people change most in the first card.
- Home tiles follow **Show settings borders**, on by default. In both styles, hovering highlights a tile and keyboard focus gives it an accent outline.
- One option is one row: its name on the left, one control on the right. Use `center::row` with a second, quieter line where the name alone is not clear.
- Rows are 32 points high, or 42 with a second line. Settings cards have 12 points of padding. The shared control handles spacing between cards. The numbers are in `wiz_ui::metrics`. Do not invent others.
- Put what few people need behind `center::more`.
- When something is missing or empty, say what it is and what to do next with `wiz_ui::Empty`. Leave out a page that makes no sense on this computer.

## Which control

| For | Use |
| --- | --- |
| On or off, at once | `center::switch` |
| One of two to four things that look different | `wiz_ui::pictures`, which shows each result |
| One of two to four words | `radio_value` |
| One of many | `wiz_ui::Dropdown` |
| An amount | `wiz_ui::Slider`, with the number beside it |
| Something to do | `wiz_ui::Button`. One `primary` in a card at most, the others `secondary` or `quiet` |
| Something done that can be undone | `wiz_ui::toast` with "Undo" |

A change takes effect at once and needs no "Apply". Settings that could lock somebody out, such as the size of the display or the firewall, ask "Keep this change?" and go back by themselves after 15 seconds.

## Questions

![A question that opened inside a page](assets/design-question.png)

Ask only before something that cannot be undone, or that costs money or time. The question opens in its place in the page with `center::question` and not in a window over it. It names what will happen and to what. The button repeats the verb: "Delete 3 files" and not "Yes". The safe answer stands beside it.

## Words

- Write for somebody who has never used a computer like this. Say "wireless" or "network" before "interface", and "sign in" before "authenticate".
- Names of options start with a capital letter and have no full stop. The quieter line is a sentence with one.
- Say what somebody gets, not how it works: "The picture on the desktop shines softly through the taskbar".
- An error says what did not work and what to try. The technical text goes in the log.
- The name of the product is on the About page and nowhere else.

## Colors

Take every color from `wiz_ui::palette(ctx)`: `text` for words, `muted` for the quieter line, `accent` for what is chosen, `danger` and `warning` only for those two things. Then the light look, high contrast and a color of one's own work without extra code. Color is never the only sign: add a tick, an icon or a word.

Text has a contrast of at least 4.5 to 1 with what is behind it. The tests of `wiz-ui` check that for the palettes. If you mix a color yourself, check it with `wiz_ui::palette::contrast`.

## Movement

Use `wiz_ui::motion` for everything that moves. It is short, stops with the switch "Smooth animations", and asks for frames only while something moves. Nothing blinks, and nothing keeps moving by itself. A page at rest draws nothing.

## Work that takes time

Never wait for a program, a file or the network while drawing. Start it with `center::Job` and show `center::waiting` until it is there. If it takes longer than a few seconds, use `wiz_ui::progress` and offer to stop it.

## Keyboard and screen reader

Everything a mouse can do has a key. Tab goes through the controls in the order they are read, and Escape closes the topmost thing. The controls of `wiz-ui` already have names for a screen reader. Something you draw yourself needs `widget_info` with a name and its state.

## Before you call it done

1. Look at the page in the test box in the dark look, the light look and high contrast (`LOOK="light"`, `LOOK="contrast"`), and in the smallest window. [tests/box](../tests/box/README.md) shows how.
2. Use it once with only the keyboard.
3. Look at what happens without the device, the service or the right to change it.
4. Search for it in Start with two words of your own.
5. Leave it open for a minute and see that it does not draw. The case `idle` counts.
