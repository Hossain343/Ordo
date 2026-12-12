//! Replaceable hardware abstraction. The default bus never dereferences host pointers.
use crate::token::{Error, Result, Span};
use std::{collections::BTreeMap, io::Write, time::Duration};
pub trait Hal {
    fn pin_read(&mut self, pin: u8, span: Span) -> Result<u8>;
    fn pin_write(&mut self, pin: u8, state: bool, span: Span) -> Result<()>;
    fn mem_read(&mut self, address: u64, span: Span) -> Result<u32>;
    fn mem_write(&mut self, address: u64, value: u32, span: Span) -> Result<()>;
    fn sleep(&mut self, micros: u64, span: Span) -> Result<()>;
}
#[derive(Default)]
pub struct SimHal {
    pub pins: BTreeMap<u8, bool>,
    pub memory: BTreeMap<u64, u32>,
    pub elapsed_us: u64,
    pub logs: Vec<String>,
    pub real_time: bool,
    pub log_writer: Option<Box<dyn Write>>,
}
impl SimHal {
    fn record(&mut self, line: String, span: Span) -> Result<()> {
        if let Some(writer) = &mut self.log_writer {
            writeln!(writer, "{line}")
                .and_then(|_| writer.flush())
                .map_err(|e| Error::new(span, format!("HAL log failed: {e}")))?;
        }
        self.logs.push(line);
        Ok(())
    }
    fn aligned(address: u64, span: Span) -> Result<()> {
        if address % 4 != 0 {
            Err(Error::new(span, "memory addresses must be 4-byte aligned"))
        } else {
            Ok(())
        }
    }
}
impl Hal for SimHal {
    fn pin_read(&mut self, pin: u8, span: Span) -> Result<u8> {
        let v = u8::from(*self.pins.get(&pin).unwrap_or(&false));
        self.record(format!("gpio read {pin} -> {v}"), span)?;
        Ok(v)
    }
    fn pin_write(&mut self, pin: u8, state: bool, span: Span) -> Result<()> {
        self.pins.insert(pin, state);
        self.record(format!("gpio write {pin} = {}", u8::from(state)), span)?;
        Ok(())
    }
    fn mem_read(&mut self, address: u64, span: Span) -> Result<u32> {
        Self::aligned(address, span)?;
        let v = *self.memory.get(&address).unwrap_or(&0);
        self.record(format!("memory read {address} -> {v}"), span)?;
        Ok(v)
    }
    fn mem_write(&mut self, address: u64, value: u32, span: Span) -> Result<()> {
        Self::aligned(address, span)?;
        if !self.memory.contains_key(&address) && self.memory.len() >= 1024 {
            return Err(Error::new(
                span,
                "simulated memory capacity (1024 words) exceeded",
            ));
        }
        self.memory.insert(address, value);
        self.record(format!("memory write {address} = {value}"), span)?;
        Ok(())
    }
    fn sleep(&mut self, micros: u64, span: Span) -> Result<()> {
        self.elapsed_us = self
            .elapsed_us
            .checked_add(micros)
            .ok_or_else(|| Error::new(span, "timer overflow"))?;
        self.record(format!("sleep {micros}us"), span)?;
        if self.real_time {
            std::thread::sleep(Duration::from_micros(micros));
        }
        Ok(())
    }
}
