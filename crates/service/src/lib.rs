//! The WinSchedulerOptimized engine: scheduling loop, execution tracking and the API a
//! front end (CLI today, Windows service + GUI later) talks to.

pub mod daemon;
pub mod engine;
pub mod ipc_server;
pub mod logging;
