// SPDX-License-Identifier: MPL-2.0
//! What differs between the games of the engine, as data. Supporting another game
//! means describing it here; decoding and playback only read these tables.

/// One instruction: group and operation, operand layout, meaning if known.
///
/// Layout letters: `b` byte, `w` word, `a` expression, `e` event block, `d` data
/// block, `f` attribute word and file, `n` index in the file name table, `c` selector
/// byte with an expression after selectors 0 and 2, `s` string, `l` number of 32 bits,
/// `z` zero byte, digit: raw bytes, `.`: ends the block.
/// `z` and `.` are not operands. Groups `fe` and `ff` have no operation byte.
pub type Instruction = (u16, &'static str, Option<Op>);

/// Meanings. The numbers are operand positions; `transition` is one whose value
/// [`Profile::transitions`] explains.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    End,
    /// Marks a place; there is nothing to do.
    Mark,
    /// Leaves the running thread's handle in its variable 7 (`0x427df0`).
    Handle,
    Jump(usize),
    /// The table is a data block of words.
    JumpTable {
        index: usize,
        table: usize,
    },
    JumpIf {
        wanted: usize,
        value: usize,
        target: usize,
    },
    Call(usize),
    Return,
    /// Puts a script file into a numbered slot. The name is a data block.
    Load {
        slot: usize,
        name: usize,
    },
    /// To a block of the script in a slot.
    FarJump {
        slot: usize,
        target: usize,
    },
    FarCall {
        slot: usize,
        target: usize,
    },
    /// Keeps a value for the [`Op::Case`] instructions behind it.
    Switch(usize),
    Case {
        value: usize,
        target: usize,
    },
    /// Runs an expression that stores.
    Store(usize),
    /// Ends the thread.
    Exit,
    /// Waits for the next tick.
    Yield,
    /// Whether a movie still plays, into thread variable 7: it has ended.
    MovieDone,
    /// Sets a fixed flag.
    FlagOn(i32),
    /// Starts a thread in a block of the script in a slot.
    Thread {
        group: usize,
        slot: usize,
        target: usize,
    },
    /// Ends, pauses or resumes all threads of a group.
    Group {
        group: usize,
        action: usize,
    },
    /// Jumps back until it was reached `count` times.
    Loop {
        target: usize,
        count: usize,
    },
    SetFlag(usize),
    ClearFlag(usize),
    FlagJump {
        wanted: usize,
        flag: usize,
        target: usize,
    },
    /// Waits as long as the flag has this value.
    FlagWait {
        value: usize,
        flag: usize,
    },
    /// Jumps if one of the buttons is pressed.
    KeyJump {
        buttons: usize,
        target: usize,
    },
    /// Writes a variable of the running thread.
    Own {
        index: usize,
        value: usize,
    },
    Talk(usize),
    Script(usize),
    CallScript(usize),
    ChoiceResult {
        address: usize,
        id: Option<usize>,
    },
    Image {
        file: usize,
        view: View,
        transition: Option<usize>,
        /// Characters stay in front of the new image.
        keep: bool,
    },
    /// Without a background image this only takes its time.
    Pan {
        view: View,
        ticks: usize,
        scale: i32,
    },
    Fill {
        color: usize,
        transition: usize,
    },
    Characters {
        list: &'static [Character],
        transition: Option<usize>,
    },
    RemoveCharacter {
        slot: usize,
        transition: Option<usize>,
    },
    /// The value of `slots` is a sum of slot numbers; without it all go.
    RemoveCharacters {
        slots: Option<usize>,
        transition: Option<usize>,
    },
    /// Three operands from here on: slots as powers of two, front to back.
    Order(usize),
    /// How many ticks the next transition takes.
    TransitionTime(usize),
    HideBox,
    Effect(usize),
    /// The value is a group in [`Profile::groups`].
    EffectStop(usize),
    Clock(usize, usize),
    /// The clock from two variables.
    ClockVariables(i32, i32),
    Perspective(usize),
    /// The number of the scene that begins.
    Section(usize),
    /// The name of the chapter that begins.
    Chapter(usize),
    Delay(usize),
    Movie(usize),
    /// Volumes go from 0 to 100.
    Music {
        track: usize,
        volume: usize,
    },
    MusicStop,
    Sound {
        name: usize,
        /// Channel, then volume.
        channel: Option<usize>,
    },
    SoundStop,
    /// Voice of the next text.
    Voice(usize),
    Wallpaper(usize),
    /// A routine of the game's program; operands in layout order.
    System(System),
}

/// Routines of *Ever17*'s program that scripts call, with the handler each follows.
/// Operands are in layout order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// Nothing happens; the operands are read and dropped.
    Nothing,
    /// `0x4270e0`: everything starts again from `startup`.
    Restart,
    /// `0x427f70`: the game ends.
    Quit,
    /// `0x427f90`: the timer starts.
    TimerStart,
    /// `0x428020`: milliseconds since the timer started, in variable 7.
    TimerRead,
    /// `0x428050`: 1 keeps the ten group words, 0 brings them back.
    KeepGroups,
    /// `0x41c5a0`: a data block becomes the second program of the thread (variable 28).
    SecondProgram,
    /// `0x41c5d0`: picture (variable 35) and delay counter (variable 6); gives up the tick.
    PictureWait,
    /// `0x41c710`: surface, width, height, cell kind, cells.
    CreateSurface,
    /// `0x41c7f0`
    FreeSurface,
    /// `0x41c820`: surface, `0xRRGGBB`.
    FillSurface,
    /// `0x41c870`: surface, cell kind, cells.
    SurfaceCells,
    /// `0x41c910`: kind of motion 0 to 6, axes as bits 1 (x) and 2 (y).
    Motion,
    /// `0x41cbc0`: variables 95 to 98.
    MotionSet,
    /// `0x41cc30`
    MotionClear,
    /// `0x41cc60`: whether the thread's picture covers a point, in variable 7.
    HitPoint,
    /// `0x41cca0`: whether it touches another thread's, in variable 7.
    HitThread,
    /// `0x41ccd0`: the first thread of a group that it touches, in variable 7.
    HitGroup,
    /// `0x41cd90`, `0x41cdc0`: the operand or 4 goes to `dword_456f90`.
    ScreenMode(Option<i32>),
    /// `0x41cdf0`: from, to.
    MoveSurface,
    /// `0x41ce30`: surface, kind, file, cell kind, cells.
    LoadSurface,
    /// `0x41cf90`: two waves of surface 67's mask.
    MaskWaves,
    /// `0x41cfd0`: surface 67's mask through a ramp from, to.
    MaskRamp,
    /// `0x41d020`
    MaskStep,
    /// `0x41d070`
    MaskSweep,
    /// `0x41d0b0`: the screen is kept in surface 62.
    KeepScreen,
    /// `0x41d110`: the delay counter (variable 6); gives up the tick.
    Wait,
    /// `0x41d470`: slot, script; called like a block, the call stack holds eight.
    CallScript,
    /// `0x41d170`: the program's state for a new story (group 10 table `0x44ccb0`).
    Reset,
    /// `0x41d590`: track, volume in hundredths.
    Music,
    /// `0x41d6d0`: the music fades out over 24 ticks and stops.
    MusicFade,
    /// `0x41d7c0`: name, repeat (1 never repeats), volume.
    Sound,
    /// `0x41d9b0`: the sound fades out over eight ticks.
    SoundFade,
    /// `0x41da30`: waits until the sound ends; skipping or a confirm press stops it.
    SoundWait,
    /// `0x41dac0`: plays a voice and gives up the tick.
    Voice,
    /// `0x41dce0`: waits until the voice ends.
    VoiceWait,
    /// `0x41dd90`: background, scroll edges, look, time; characters stay.
    ScrolledBackground,
    /// `0x41dfe0`: edges to scroll towards, speed.
    Scroll,
    /// `0x41e170`: background picture, look, time.
    Background,
    /// `0x41e550`: background colour 0 black, 1 white, else red; look, time.
    Fill,
    /// `0x41e780`: what the background thread does next.
    BackgroundStep,
    /// `0x41eb90`: slot, picture, position, look.
    Character,
    /// `0x41f150`: slot, look.
    RemoveCharacter,
    /// `0x41f4a0`: waits until the characters have changed.
    CharacterWait,
    /// `0x41f4c0`: two slots, two pictures, two positions, look.
    TwoCharacters,
    /// `0x41f9c0`: slots as bits, look.
    RemoveCharacters,
    /// `0x41fc10`: the slots from front to back.
    Order,
    /// `0x41fcb0`: brightness of slots in fifteenths, above 15 the tint.
    Brightness,
    /// `0x41fd70`: three pictures, three positions, look.
    ThreeCharacters,
    /// `0x420210`: the text box closes.
    CloseTextBox,
    /// `0x4202e0`: the text box opens.
    OpenTextBox,
    /// `0x420400`: the options of a choice open; result variable, first option.
    Choice,
    /// `0x420850`: the choice follows the reader (0) or its cursor moves (1).
    ChoiceStep,
    /// `0x420e50`: four sparks along the cursor's way.
    ChoiceSparks,
    /// `0x421200`: a page of the calendar.
    Calendar,
    /// `0x421540`: waits, counting the delay counter; skipping ends it.
    Delay,
    /// `0x4215c0`: month and day on the clock surface.
    Clock,
    /// `0x4217c0`: starts an effect from the table at `0x44d378`.
    EffectStart,
    /// `0x4217f0`: stops effects through the table at `0x44d328`.
    EffectStop,
    /// `0x421820`: gives up every tick without going on.
    Stall,
    /// `0x421830`: how a particle thread moves.
    Particle,
    /// `0x421c10`: the scene number whose flag (550 on) is set when the next begins.
    Scene,
    /// `0x421c60`: system data: 0 read, 1 write, 2 set up, 10 the thread's, 100 save.
    SystemData,
    /// `0x421d40`: the text box, its log and the saved game routines.
    TextWindow,
    /// `0x4223a0`: background picture, look, time; the text box stays.
    QueuedBackground,
    /// `0x422cf0`: the characters that a load brought back.
    ShowQueuedCharacters,
    /// `0x4230b0`: unlocks of the extras.
    Unlocks,
    /// `0x4230c0`: the title menu.
    TitleMenu,
    /// `0x4236e0`: the text box's look.
    TextBoxLook,
    /// `0x423a10`: music: 0 play, 1 stop, 2 load, 3 resume.
    MusicControl,
    /// `0x423c80`: the closing credits.
    Credits,
    /// `0x423d00`: the program's own screens.
    Screen,
    /// `0x424290`: 0 whether music plays, 1 the disc's drive, in variable 7.
    Query,
    /// `0x424310`: the fourth character's picture.
    FourthCharacter,
    /// `0x424470`: a text colour: number, low byte, high byte.
    TextColor,
    /// `0x4244d0`: slot, position.
    CharacterX,
    /// `0x424540`: a variable becomes 0.
    Clear,
    /// `0x424570`: slots as bits, value of variables 547 to 550.
    CharacterParameter,
    /// `0x4245d0`: slot, x, y.
    CharacterPosition,
    /// `0x424690`: track, loop start and end.
    MusicLoop,
    /// `0x4247b0`: marks a picture as seen.
    Seen,
    /// `0x4247f0`: the name of the scene on the clock surface.
    SceneName,
    /// `0x424e90`: a movie starts.
    Movie,
    /// `0x424fa0`: the movie closes and the music starts again.
    MovieClose,
    /// `0x425130`: the movie is shown (1) or hidden (0).
    MovieShow,
    /// `0x4251d0`: whether the movie still plays, in variable 7.
    MovieDone,
    /// `0x4252b0`: whether the movie is before a hundredth of a second, in variable 7.
    MovieBefore,
    /// `0x4252f0`: two data blocks for the movie screens.
    MovieData,
    /// `0x4239e0`: clears the drawing surface 68.
    ClearDrawing,
    /// `0x4226c0`: part of a background picture, look, time, rectangle.
    BackgroundPart,
    /// `0x424810`: the background view moves to a rectangle in ticks.
    Zoom,
    /// `0x424c50`: music volume in hundredths of the setting.
    MusicVolume,
    /// `0x422b00`: the background that a load brought back.
    ShowQueuedBackground,
    /// `0x424ca0`: a flash: ticks, white.
    Flash,
    /// `0x424dc0`: text box colour 0 to 3.
    TextBoxColor,
}

/// The part of an image that fills the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Whole,
    /// Four operands from here on: x, y, width, height.
    Rect(usize),
    /// A screen-sized part; the operand counts steps of 300 lines from the top.
    Step(usize),
    Top,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Character {
    pub slot: Slot,
    pub file: usize,
    pub position: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    Operand(usize),
    Fixed(i32),
}

/// Conversation tokens; every other byte from 0x20 on, tab and line feed are text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TokenKind {
    /// No known meaning; the layout uses `a` and `b`.
    Other(&'static str),
    NewLine,
    /// Waits for the reader; the page stays open.
    Wait,
    /// The page is over.
    Page,
    /// An expression: ticks to wait inside a page.
    Pause,
    Section,
    /// An expression that decides whether the next option is offered; an empty one
    /// offers it.
    Condition,
    /// A string.
    Voice,
    /// A subtype: 0 starts a choice with an id, 1 is an option, 2 one with a condition.
    Choice,
    /// Option number and text; the first one starts a choice.
    Option,
    /// A subtype: 4 ends the page.
    Format,
    /// A size; from here on the page has large letters. Only 3 is known.
    Size,
}

/// Horizontal placement of character images; all stand on the lower edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    /// The image knows its place; the position moves it from `origin` in steps of
    /// `scale` pixels.
    Stored { origin: f32, scale: f32 },
    /// The centre is at `first + step * position`.
    Centre { first: f32, step: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    /// At once.
    Cut,
    Fade,
    /// Vertical bars that turn around, to one side or the other.
    Bars {
        reverse: bool,
    },
}

/// What stopping an effect group ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stops {
    All,
    /// These effects; an empty list ends nothing.
    Only(&'static [i32]),
}

/// Named as in the references. How they look here is this crate's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Effect {
    StrongShake,
    Shake,
    LongShake,
    Mist,
    Rays,
    WhiteEdges,
    Petals,
    Rain,
    Snow,
    Filter,
    Blink,
    Flash,
    /// The variable holds the direction: 0 to the right, 1 to the left, 2 both.
    PinkBars {
        direction: i32,
    },
}

#[derive(Debug, PartialEq)]
pub struct Archives {
    pub scripts: &'static str,
    pub backgrounds: &'static str,
    pub characters: &'static str,
    pub voices: &'static str,
    pub sounds: &'static str,
    pub music: &'static str,
    /// Pictures of the program's own screens; archive 3 of [`crate::surface::SurfaceOp::Load`].
    pub system: &'static str,
}

#[derive(Debug, PartialEq)]
pub struct Profile {
    /// Also marks saves.
    pub name: &'static str,
    /// First scenario file. Together with the archives it identifies the game.
    pub start: &'static str,
    pub archives: Archives,
    /// Searched in order.
    pub instructions: &'static [&'static [Instruction]],
    /// Instructions whose meaning is likely but not shown by any source. They count
    /// as unknown and only run when the machine is lenient.
    pub unconfirmed: &'static [&'static [u16]],
    /// Lengths borrowed from another game; meanings are not taken over.
    pub borrowed: &'static [&'static [Instruction]],
    /// What the program's own routines do, from its handler tables. A machine that
    /// starts with the program's own first script ([`crate::machine::Machine::program`])
    /// looks here before [`Profile::instructions`]; empty where the program has not
    /// been read.
    pub program: &'static [Instruction],
    pub tokens: &'static [(u8, TokenKind)],
    /// Colours of [`Op::Fill`].
    pub colors: &'static [(i32, [u8; 3])],
    /// Text box tint by [`Op::Perspective`]; the first one is the default.
    pub tints: &'static [(i32, [u8; 3])],
    pub transitions: &'static [(i32, Transition)],
    /// 0 is always "none".
    pub effects: &'static [(i32, Effect)],
    /// Which effects [`Op::EffectStop`] ends.
    pub groups: &'static [(i32, Stops)],
    /// Music file names: this, then the track number with two digits.
    pub track_prefix: Option<&'static str>,
    /// Sounds on channel 0 whose name has this ending repeat.
    pub loop_ending: Option<&'static str>,
    /// Folder and extension of movies.
    pub movies: Option<[&'static str; 2]>,
    /// Variables that outlive a playthrough.
    pub kept: &'static [i32],
    pub placement: Placement,
    /// Character names are tried without these endings when the image is missing.
    pub endings: &'static [&'static str],
}

/// Finds a value by its number.
pub fn find<T: Copy>(table: &[(i32, T)], number: i32) -> Option<T> {
    table.iter().find(|row| row.0 == number).map(|row| row.1)
}

const COMMON: &[Instruction] = &[
    (0x0000, "", Some(Op::Exit)),
    (
        0x0001,
        "aae",
        Some(Op::Thread {
            group: 0,
            slot: 1,
            target: 2,
        }),
    ),
    (0x0004, "bad", Some(Op::Load { slot: 1, name: 2 })),
    (0x0005, "a", Some(Op::Delay(0))),
    (0x0006, ".", Some(Op::End)),
    (0x0007, "e.", Some(Op::Jump(0))),
    (0x0008, "ad.", Some(Op::JumpTable { index: 0, table: 1 })),
    (
        0x000a,
        "bae",
        Some(Op::JumpIf {
            wanted: 0,
            value: 1,
            target: 2,
        }),
    ),
    (0x000b, "e", Some(Op::Call(0))),
    (0x000c, "aw", Some(Op::FarJump { slot: 0, target: 1 })),
    (0x000d, "aw", Some(Op::FarCall { slot: 0, target: 1 })),
    (0x000e, ".", Some(Op::Return)),
    (
        0x000f,
        "wa",
        Some(Op::Loop {
            target: 0,
            count: 1,
        }),
    ),
    (
        0x0010,
        "bae",
        Some(Op::FlagJump {
            wanted: 0,
            flag: 1,
            target: 2,
        }),
    ),
    (0x0011, "ba", Some(Op::FlagWait { value: 0, flag: 1 })),
    (0x0012, "a", Some(Op::SetFlag(0))),
    (0x0013, "a", Some(Op::ClearFlag(0))),
    // e17p always jumps but doubts it; ever17-web goes past it and reaches all endings.
    (
        0x0015,
        "baae",
        Some(Op::KeyJump {
            buttons: 1,
            target: 3,
        }),
    ),
    (
        0x0019,
        "aa",
        Some(Op::Group {
            group: 0,
            action: 1,
        }),
    ),
    (0xfe00, "a", Some(Op::Store(0))),
    (0xff00, "w", Some(Op::Talk(0))),
];

const fn character(slot: Slot, file: usize, position: usize) -> Character {
    Character {
        slot,
        file,
        position,
    }
}

const WHOLE: Op = Op::Image {
    file: 0,
    view: View::Whole,
    transition: None,
    keep: false,
};

const fn image(view: View, transition: usize, keep: bool) -> Op {
    Op::Image {
        file: 0,
        view,
        transition: Some(transition),
        keep,
    }
}

/// *Ever17* numbers its three character slots 1, 2 and 4.
const LAST_SLOT: Slot = Slot::Fixed(4);

const EVER17_INSTRUCTIONS: &[Instruction] = &[
    (0x001a, "", Some(Op::Handle)),
    (0x0003, "", Some(Op::System(System::Restart))),
    (0x0020, "", Some(Op::System(System::Quit))),
    (0x0021, "", Some(Op::System(System::TimerStart))),
    // `0x428000`: gives up the rest of the tick.
    (0x0023, "", Some(Op::Yield)),
    (0x0024, "", Some(Op::System(System::TimerRead))),
    (0x0025, "b", Some(Op::System(System::KeepGroups))),
    (0x0026, "a", Some(Op::Switch(0))),
    (
        0x0027,
        "ae",
        Some(Op::Case {
            value: 0,
            target: 1,
        }),
    ),
    // `0x4280f0`: sets flag 37.
    (0x0028, "", Some(Op::FlagOn(37))),
];

/// *Ever17*'s groups 01 and 10; *Never7* borrows their layouts.
const EVER17_GROUPS: &[Instruction] = &[
    // Group 01 from Ever17's handler table at `0x44c620`: off-screen surfaces (`0x42bc70`
    // creates a 32-bit DIB per id) and thread motion.
    (0x0100, "d", Some(Op::System(System::SecondProgram))),
    (0x0101, "aa", Some(Op::System(System::PictureWait))),
    (0x0102, "a4nad", Some(Op::System(System::Nothing))),
    (0x0103, "aaaad", Some(Op::System(System::CreateSurface))),
    (0x0104, "a", Some(Op::System(System::FreeSurface))),
    (0x0105, "aa", Some(Op::System(System::FillSurface))),
    (0x0106, "aad", Some(Op::System(System::SurfaceCells))),
    (0x0107, "aa", Some(Op::System(System::Motion))),
    (0x0108, "aaaa", Some(Op::System(System::MotionSet))),
    (0x0109, "", Some(Op::System(System::MotionClear))),
    (0x010a, "aa", Some(Op::System(System::HitPoint))),
    (0x010b, "a", Some(Op::System(System::HitThread))),
    (0x010c, "a", Some(Op::System(System::HitGroup))),
    (0x010d, "", Some(Op::System(System::Nothing))),
    (0x010e, "", Some(Op::System(System::Nothing))),
    (0x010f, "aa", Some(Op::System(System::Nothing))),
    (0x0110, "a", Some(Op::System(System::ScreenMode(Some(1))))),
    (0x0111, "", Some(Op::System(System::ScreenMode(Some(4))))),
    (0x0112, "aa", Some(Op::System(System::MoveSurface))),
    (0x0113, "aa4nad", Some(Op::System(System::LoadSurface))),
    (0x0114, "aa", Some(Op::System(System::MaskWaves))),
    (0x0115, "aa", Some(Op::System(System::MaskRamp))),
    (0x0116, "aa", Some(Op::System(System::MaskStep))),
    (0x0117, "aa", Some(Op::System(System::MaskSweep))),
    (0x0118, "", Some(Op::System(System::KeepScreen))),
    (0x0119, "a", Some(Op::System(System::Wait))),
    (0x1000, "", None),
    (0x1001, "s.", Some(Op::Script(0))),
    (
        0x1003,
        "aa",
        Some(Op::Music {
            track: 0,
            volume: 1,
        }),
    ),
    (0x1004, "", Some(Op::MusicStop)),
    (
        0x1005,
        "saa",
        Some(Op::Sound {
            name: 0,
            channel: Some(1),
        }),
    ),
    (0x1006, "", Some(Op::SoundStop)),
    // `0x41da30`: waits until sound channel 0 ends; a confirm press or skipping stops
    // it. The reader's own pace already covers it here.
    (0x1007, "", Some(Op::Mark)),
    (0x1008, "s2", Some(Op::Chapter(0))),
    (0x100c, "faa", Some(image(View::Whole, 1, false))),
    (
        0x100d,
        "aaa",
        Some(Op::Fill {
            color: 0,
            transition: 1,
        }),
    ),
    (0x100e, "a", None),
    (
        0x100f,
        "afaa",
        Some(Op::Characters {
            list: &[character(Slot::Operand(0), 1, 2)],
            transition: Some(3),
        }),
    ),
    (
        0x1010,
        "aa",
        Some(Op::RemoveCharacter {
            slot: 0,
            transition: Some(1),
        }),
    ),
    (
        0x1012,
        "aaffaaa",
        Some(Op::Characters {
            list: &[
                character(Slot::Operand(0), 2, 4),
                character(Slot::Operand(1), 3, 5),
            ],
            transition: Some(6),
        }),
    ),
    (
        0x1013,
        "aa",
        Some(Op::RemoveCharacters {
            slots: Some(0),
            transition: Some(1),
        }),
    ),
    (0x1014, "aaa", Some(Op::Order(0))),
    // `0x41fcb0`: brightness of character slot 0 or 1 (and the slots in bits 2 and 3) in
    // fifteenths; above 15 a mode. Characters keep their own look here.
    (0x1015, "aa", Some(Op::Mark)),
    (
        0x1016,
        "fffaaaa",
        Some(Op::Characters {
            list: &[
                character(Slot::Fixed(1), 0, 3),
                character(Slot::Fixed(2), 1, 4),
                character(LAST_SLOT, 2, 5),
            ],
            transition: Some(6),
        }),
    ),
    (0x1018, "", Some(Op::HideBox)),
    (0x1019, "", Some(Op::Mark)),
    (
        0x101a,
        "aa",
        Some(Op::ChoiceResult {
            address: 0,
            id: Some(1),
        }),
    ),
    (0x101b, "a", None),
    (0x101d, "f", Some(WHOLE)),
    (0x101e, "a", Some(Op::Delay(0))),
    (0x101f, "aa", Some(Op::Clock(0, 1))),
    (0x1020, "a", Some(Op::Effect(0))),
    (0x1021, "a", Some(Op::EffectStop(0))),
    (0x1023, "a", None),
    (0x1024, "a", Some(Op::Section(0))),
    (0x1025, "a", None),
    (0x1026, "a", None),
    (0x1027, "faa", Some(image(View::Whole, 1, false))),
    // `0x422cf0`: shows the character picture queued by `10-27`.
    (0x1028, "", None),
    (0x1029, "", None),
    (0x102a, "a", None),
    // `0x4236e0`: the text box's picture (0 to 2) and fading (3, 4); own look here.
    (0x102b, "a", Some(Op::Mark)),
    (0x102c, "c", None),
    (0x102d, "a", None),
    (0x102e, "aa", None),
    (0x1037, "f", Some(Op::Wallpaper(0))),
    (0x1038, "", None),
    (0x1039, "s", Some(Op::Movie(0))),
    // `0x424fa0` closes the movie and starts the music again, `0x425130` shows (1) or
    // hides (0) its layer and `0x4251d0` leaves in thread variable 7 whether it still
    // plays. The player plays a movie through at `1039`, so it has ended by then.
    (0x103a, "", Some(Op::Mark)),
    (0x103b, "a", Some(Op::Mark)),
    (0x103c, "", Some(Op::MovieDone)),
    // `0x4252f0`: two data blocks.
    (0x103e, "dd", None),
    (0x103f, "a", None),
    (0x1040, "faaaaaa", Some(image(View::Rect(3), 1, true))),
    (
        0x1041,
        "aaaaa",
        Some(Op::Pan {
            view: View::Rect(0),
            ticks: 4,
            scale: 1,
        }),
    ),
    // `0x424c50`: music volume in hundredths of the setting; the player keeps its own.
    (0x1043, "a", Some(Op::Mark)),
    (0x1044, "", None),
    (0x1045, "aa", Some(Op::TransitionTime(0))),
    (0x1046, "a", Some(Op::Perspective(0))),
    // `0x427280` reads a word.
    (0x8005, "w", Some(Op::Delay(0))),
    (0x8013, "w", Some(Op::ClearFlag(0))),
    (0x8018, "bl", Some(Op::Own { index: 0, value: 1 })),
    // Group 10 layouts read from the handler table at `0x44ccb0`.
    (0x1002, "as", None),
    (0x1009, "", None),
    (0x100a, "faaa", None),
    (0x100b, "aa", None),
    (0x101c, "aad", None),
    (0x102f, "a", None),
    (0x1030, "f", None),
    (0x1031, "aaa", None),
    (0x1032, "aa", None),
    (0x1033, "a", None),
    (0x1034, "aa", None),
    (0x1035, "aaa", None),
    (0x1036, "aaa", None),
    (0x103d, "a", None),
];

/// *Ever17*'s group 10 by its handler table at `0x44ccb0`, for the program's own start.
/// The three empty slots (`0x426f60`) never go on.
const EVER17_PROGRAM: &[Instruction] = &[
    (0x1000, "", Some(Op::System(System::Reset))),
    // `0x41d3b0` loads into the thread's slot and goes to its start.
    (0x1001, "s.", Some(Op::Script(0))),
    (0x1002, "as.", Some(Op::System(System::CallScript))),
    (0x1003, "aa", Some(Op::System(System::Music))),
    (0x1004, "", Some(Op::System(System::MusicFade))),
    (0x1005, "saa", Some(Op::System(System::Sound))),
    (0x1006, "", Some(Op::System(System::SoundFade))),
    (0x1007, "", Some(Op::System(System::SoundWait))),
    (0x1008, "s", Some(Op::System(System::Voice))),
    (0x1009, "", Some(Op::System(System::VoiceWait))),
    (0x100a, "faaa", Some(Op::System(System::ScrolledBackground))),
    (0x100b, "aa", Some(Op::System(System::Scroll))),
    (0x100c, "faa", Some(Op::System(System::Background))),
    (0x100d, "aaa", Some(Op::System(System::Fill))),
    (0x100e, "a", Some(Op::System(System::BackgroundStep))),
    (0x100f, "afaa", Some(Op::System(System::Character))),
    (0x1010, "aa", Some(Op::System(System::RemoveCharacter))),
    (0x1011, "", Some(Op::System(System::CharacterWait))),
    (0x1012, "aaffaaa", Some(Op::System(System::TwoCharacters))),
    (0x1013, "aa", Some(Op::System(System::RemoveCharacters))),
    (0x1014, "aaa", Some(Op::System(System::Order))),
    (0x1015, "aa", Some(Op::System(System::Brightness))),
    (0x1016, "fffaaaa", Some(Op::System(System::ThreeCharacters))),
    (0x1017, "", None),
    (0x1018, "", Some(Op::System(System::CloseTextBox))),
    (0x1019, "", Some(Op::System(System::OpenTextBox))),
    (0x101a, "aa", Some(Op::System(System::Choice))),
    (0x101b, "a", Some(Op::System(System::ChoiceStep))),
    (0x101c, "aad", Some(Op::System(System::ChoiceSparks))),
    (0x101d, "f", Some(Op::System(System::Calendar))),
    (0x101e, "a", Some(Op::System(System::Delay))),
    (0x101f, "aa", Some(Op::System(System::Clock))),
    (0x1020, "a", Some(Op::System(System::EffectStart))),
    (0x1021, "a", Some(Op::System(System::EffectStop))),
    (0x1022, "", Some(Op::System(System::Stall))),
    (0x1023, "a", Some(Op::System(System::Particle))),
    (0x1024, "a", Some(Op::System(System::Scene))),
    (0x1025, "a", Some(Op::System(System::SystemData))),
    (0x1026, "a", Some(Op::System(System::TextWindow))),
    (0x1027, "faa", Some(Op::System(System::QueuedBackground))),
    (0x1028, "", Some(Op::System(System::ShowQueuedCharacters))),
    (0x1029, "", Some(Op::System(System::Unlocks))),
    (0x102a, "a", Some(Op::System(System::TitleMenu))),
    (0x102b, "a", Some(Op::System(System::TextBoxLook))),
    (0x102c, "c", Some(Op::System(System::MusicControl))),
    (0x102d, "a", Some(Op::System(System::Credits))),
    (0x102e, "aa", Some(Op::System(System::Screen))),
    (0x102f, "a", Some(Op::System(System::Query))),
    (0x1030, "f", Some(Op::System(System::FourthCharacter))),
    (0x1031, "aaa", Some(Op::System(System::TextColor))),
    (0x1032, "aa", Some(Op::System(System::CharacterX))),
    (0x1033, "a", Some(Op::System(System::Clear))),
    (0x1034, "aa", Some(Op::System(System::CharacterParameter))),
    (0x1035, "aaa", Some(Op::System(System::CharacterPosition))),
    (0x1036, "aaa", Some(Op::System(System::MusicLoop))),
    (0x1037, "f", Some(Op::System(System::Seen))),
    (0x1038, "", Some(Op::System(System::SceneName))),
    (0x1039, "s", Some(Op::System(System::Movie))),
    (0x103a, "", Some(Op::System(System::MovieClose))),
    (0x103b, "a", Some(Op::System(System::MovieShow))),
    (0x103c, "", Some(Op::System(System::MovieDone))),
    (0x103d, "a", Some(Op::System(System::MovieBefore))),
    (0x103e, "dd", Some(Op::System(System::MovieData))),
    (0x103f, "a", Some(Op::System(System::ClearDrawing))),
    (0x1040, "faaaaaa", Some(Op::System(System::BackgroundPart))),
    (0x1041, "aaaaa", Some(Op::System(System::Zoom))),
    (0x1042, "", None),
    (0x1043, "a", Some(Op::System(System::MusicVolume))),
    (0x1044, "", Some(Op::System(System::ShowQueuedBackground))),
    (0x1045, "aa", Some(Op::System(System::Flash))),
    (0x1046, "a", Some(Op::System(System::TextBoxColor))),
    (0x1047, "", None),
];

/// Meanings that the descendant engine shows, with the same numbers and operands.
/// *Ever17*'s program confirms them (its handler tables are at `0x44dac4` for group 00
/// and `0x44db8c` for group 80, which is group 00 with plain numbers in place of
/// expressions); *Never7*'s program has not been read, so they stay unconfirmed there.
const DESCENT: &[u16] = &[
    0x0000, 0x0001, 0x0004, 0x000c, 0x000d, 0x000f, 0x0010, 0x0011, 0x0012, 0x0013, 0x0019,
];
const NEVER7_DESCENT: &[u16] = &[0x8001, 0x8011, 0x8012];

pub static EVER17: Profile = Profile {
    name: "Ever17",
    start: "op00",
    archives: Archives {
        scripts: "script.dat",
        backgrounds: "bg.dat",
        characters: "chara.dat",
        voices: "voice.dat",
        sounds: "se.dat",
        music: "bgm.dat",
        system: "system.dat",
    },
    instructions: &[COMMON, EVER17_INSTRUCTIONS, EVER17_GROUPS],
    // Ever17PC.exe's handler tables confirm these (group 00 `0x44dac4`, 80 `0x44db8c`).
    unconfirmed: &[],
    borrowed: &[],
    program: EVER17_PROGRAM,
    tokens: &[
        (0x00, TokenKind::Other("")),
        (0x01, TokenKind::NewLine),
        (0x02, TokenKind::Wait),
        (0x03, TokenKind::Page),
        (0x04, TokenKind::Pause),
        (0x05, TokenKind::Other("a")),
        (0x0a, TokenKind::Condition),
        (0x0b, TokenKind::Choice),
        (0x0c, TokenKind::Other("")),
        (0x0d, TokenKind::Voice),
        (0x0e, TokenKind::Section),
        (0x10, TokenKind::Format),
        (0x11, TokenKind::Size),
        (0x14, TokenKind::Other("b")),
    ],
    // e17p marks 3 as unconfirmed.
    colors: &[(0, [0; 3]), (1, [255; 3]), (3, [255, 0, 0])],
    tints: &[(0, [32, 32, 32]), (1, [16, 64, 32]), (2, [16, 32, 80])],
    // Ever17PC.exe only stores the number (`0x456fc8`); system.scr draws it. 7 and 8 are
    // rare (12 uses) and take this crate's fade like 3 and 6.
    transitions: &[
        (0, Transition::Cut),
        (3, Transition::Fade),
        (6, Transition::Fade),
        (7, Transition::Fade),
        (8, Transition::Fade),
    ],
    // Numbers and names are from the game's own effect test, by the account of
    // ever17-web. 48 and 49 draw on a map.
    // Ever17PC.exe starts effects from the table at `0x44d378` and stops groups of them
    // from `0x44d328`; numbers that share a start function share its look here.
    effects: &[
        (0, Effect::StrongShake),
        (1, Effect::StrongShake),
        (2, Effect::Shake),
        (4, Effect::StrongShake),
        (5, Effect::Shake),
        (8, Effect::LongShake),
        (12, Effect::LongShake),
        (18, Effect::Petals),
        (19, Effect::Mist),
        (26, Effect::Rain),
        (27, Effect::Rays),
        (32, Effect::WhiteEdges),
        (41, Effect::Snow),
        (44, Effect::Filter),
        (45, Effect::Blink),
        (46, Effect::Flash),
        (47, Effect::PinkBars { direction: 570 }),
    ],
    // Each group ends the effects whose program tasks (300 to 335) its stop function ends.
    groups: &[
        (0, Stops::Only(&[19, 20, 22, 23])),
        (1, Stops::Only(&[19, 20, 22, 23])),
        (2, Stops::Only(&[19, 20, 22, 23])),
        (3, Stops::Only(&[19, 20, 21, 22, 23, 24])),
        (4, Stops::Only(&[21, 23, 24])),
        (5, Stops::Only(&[])),
        (6, Stops::Only(&[26])),
        (7, Stops::Only(&[27, 28, 29, 30])),
        (8, Stops::All),
        (9, Stops::Only(&[31])),
        (10, Stops::Only(&[])),
        (
            11,
            Stops::Only(&[0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 12, 13, 14]),
        ),
        (12, Stops::Only(&[15, 16, 17, 18])),
        (13, Stops::Only(&[32, 45, 46])),
        (14, Stops::Only(&[41])),
        (15, Stops::Only(&[48, 49])),
        (16, Stops::Only(&[44])),
    ],
    track_prefix: Some("bgm"),
    loop_ending: Some("L"),
    movies: Some(["movie", "e17"]),
    // Which endings were seen, and what that unlocks.
    kept: &[1039, 1040, 1043, 1046, 1049, 1050, 1265],
    placement: Placement::Stored {
        origin: 320.0,
        scale: 1.25,
    },
    endings: &[],
};

const NEVER7_INSTRUCTIONS: &[Instruction] = &[
    (0x0003, "", None),
    (0x001a, "", None),
    (0x0020, "", None),
    (0x0021, "", None),
    (0x0022, "a", None),
    (0x0102, "aafad", None),
    (0x0103, "aaaad", None),
    (0x0113, "aafad", None),
    (0x0117, "aa", None),
    (0x1000, "", None),
    (0x1001, "a", Some(Op::Effect(0))),
    (0x1002, "a", None),
    (
        0x1003,
        "a",
        Some(Op::ChoiceResult {
            address: 0,
            id: None,
        }),
    ),
    (0x1004, "s.", Some(Op::Script(0))),
    (0x1005, "as", Some(Op::CallScript(1))),
    (0x1006, "a", None),
    (0x1007, "", None),
    (
        0x1008,
        "sa",
        Some(Op::Sound {
            name: 0,
            channel: None,
        }),
    ),
    (0x1009, "", None),
    (0x100a, "", None),
    (0x100b, "s", Some(Op::Voice(0))),
    (0x100c, "faaa", Some(image(View::Step(1), 2, false))),
    (0x100d, "a", None),
    // Three ticks per unit is a guess of the reference.
    (
        0x100e,
        "aa",
        Some(Op::Pan {
            view: View::Step(0),
            ticks: 1,
            scale: 3,
        }),
    ),
    (0x100f, "aaa", None),
    (0x1010, "faa", Some(image(View::Top, 1, false))),
    (
        0x1011,
        "afaa",
        Some(Op::Characters {
            list: &[character(Slot::Operand(0), 1, 2)],
            transition: None,
        }),
    ),
    (
        0x1012,
        "aa",
        Some(Op::RemoveCharacter {
            slot: 0,
            transition: None,
        }),
    ),
    (0x1014, "fafa", None),
    (
        0x1015,
        "a",
        Some(Op::RemoveCharacters {
            slots: None,
            transition: None,
        }),
    ),
    (0x1016, "aa", None),
    (0x1017, "", Some(Op::ClockVariables(252, 253))),
    (0x101a, "a", None),
    (0x101b, "f", None),
    (0x101c, "", None),
    (0x101e, "", None),
    (0x1022, "s", Some(Op::Movie(0))),
    (0x1023, "", None),
    (0x1027, "a", None),
    (0x1028, "", None),
    (0x1029, "", None),
    (0x102c, "a", None),
    (0x102d, "", None),
    (0x102e, "a", None),
    (
        0x8001,
        "bbe",
        Some(Op::Thread {
            group: 0,
            slot: 1,
            target: 2,
        }),
    ),
    (0x8011, "bw", Some(Op::FlagWait { value: 0, flag: 1 })),
    (0x8012, "w", Some(Op::SetFlag(0))),
];

/// The reference reads groups 01, 10 and 80 of *Never7* with *Ever17*'s lengths where
/// it has no own ones, but not group 00.
pub static NEVER7: Profile = Profile {
    name: "Never7",
    start: "op",
    archives: Archives {
        scripts: "script.dat",
        backgrounds: "bg.dat",
        characters: "chara.dat",
        voices: "wave.dat",
        sounds: "se.dat",
        music: "bgm.dat",
        system: "system.dat",
    },
    instructions: &[COMMON, NEVER7_INSTRUCTIONS],
    unconfirmed: &[DESCENT, NEVER7_DESCENT],
    borrowed: &[EVER17_GROUPS],
    program: &[],
    tokens: &[
        (0x00, TokenKind::Other("")),
        (0x01, TokenKind::NewLine),
        (0x02, TokenKind::Wait),
        (0x03, TokenKind::Page),
        (0x04, TokenKind::Pause),
        (0x05, TokenKind::Other("aa")),
        (0x0b, TokenKind::Option),
        (0x0c, TokenKind::Other("")),
    ],
    colors: &[],
    tints: &[(0, [32, 32, 32])],
    transitions: &[
        (0, Transition::Fade),
        (4, Transition::Bars { reverse: false }),
        (5, Transition::Bars { reverse: true }),
    ],
    effects: &[(28, Effect::Rays), (32, Effect::WhiteEdges)],
    groups: &[],
    track_prefix: None,
    loop_ending: None,
    movies: None,
    kept: &[],
    placement: Placement::Centre {
        first: 600.0,
        step: -200.0,
    },
    endings: &["NA", "D", "N"],
};

/// Every game that [`crate::resources::Game::open`] recognises.
pub static PROFILES: &[&Profile] = &[&EVER17, &NEVER7];

impl Profile {
    /// The layout and meaning of an instruction.
    pub fn instruction(&self, code: u16) -> Option<(&'static str, Option<Op>)> {
        self.instruction_in(code, false)
    }

    /// The layout and meaning of an instruction, with [`Profile::program`] first when
    /// `program` is set.
    pub fn instruction_in(&self, code: u16, program: bool) -> Option<(&'static str, Option<Op>)> {
        if program && let Some(row) = self.program.iter().find(|row| row.0 == code) {
            return Some((row.1, row.2));
        }
        let search = |tables: &[&'static [Instruction]]| {
            tables
                .iter()
                .copied()
                .flatten()
                .find(|row| row.0 == code)
                .copied()
        };
        match search(self.instructions) {
            Some((_, layout, op)) => Some((layout, op)),
            None => search(self.borrowed).map(|(_, layout, _)| (layout, None)),
        }
    }

    /// Whether the meaning of an instruction is likely but not shown.
    pub fn is_unconfirmed(&self, code: u16) -> bool {
        self.unconfirmed.iter().any(|list| list.contains(&code))
    }

    pub fn token(&self, code: u8) -> Option<TokenKind> {
        self.tokens
            .iter()
            .find(|row| row.0 == code)
            .map(|row| row.1)
    }
}
