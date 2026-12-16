//! Export the weights of an archived training run without advancing the optimizer.
use minase_trainer::nnue::layerstack::{Checkpoint, export};
use std::{env, fs::File, io::Write};

fn main() {
    let [_, input, output]: [_; 3] = env::args().collect::<Vec<_>>().try_into().unwrap();
    let saved = Checkpoint::read(&input).unwrap();
    let bytes = export(&saved.parameters, saved.settings.scale).unwrap();
    File::create_new(output).unwrap().write_all(&bytes).unwrap();
}
