//! Runs the small models in assets/models on the processor, the same way on every Windows. Getting a graphics card ready
//! for one took far longer than the work.

use super::{Outcome, Reason, Trouble};
use rten::{ModelOptions, op_registry};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};

pub(super) struct Model(rten::Model);

impl Model {
    pub fn load(bytes: &'static [u8]) -> Outcome<Self> {
        // Only what the models are made of: the rest would make the program larger.
        let known = op_registry!(
            Add,
            Cast,
            Concat,
            Conv,
            ConvTranspose,
            Div,
            Erf,
            Gather,
            GlobalAveragePool,
            HardSigmoid,
            LSTM,
            MatMul,
            MaxPool,
            Mul,
            ReduceMean,
            Relu,
            Resize,
            Shape,
            Sigmoid,
            Slice,
            Softmax,
            Squeeze,
            Tanh,
            Transpose,
            Unsqueeze
        );
        let model = ModelOptions::with_ops(known).load_static_slice(bytes);
        Ok(Self(model.map_err(|e| Trouble::new(Reason::Unknown, e))?))
    }

    /// `values` go in as planes, each with rows of `width`, and all that comes out is told one after the other.
    pub fn run(&self, planes: usize, width: usize, values: Vec<f32>) -> Outcome<Vec<f32>> {
        let height = values.len() / planes / width;
        let input = NdTensor::from_data([1, planes, height, width], values);
        let trouble = |e: &dyn std::fmt::Display| Trouble::new(Reason::Unknown, e);
        let output = self.0.run_one(input.into(), None).map_err(|e| trouble(&e))?;
        let output: Tensor<f32> = output.try_into().map_err(|e| trouble(&e))?;
        Ok(output.to_vec())
    }
}
