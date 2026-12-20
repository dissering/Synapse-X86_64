                                                                                
                                                                                
                                        
   
                                                                        
                                                          

#![allow(clippy::missing_safety_doc)]

pub mod abi;
pub mod bytecode;
mod capability_probe;
pub mod env_native;
pub mod exec;
pub mod layout;
pub mod memory;
mod namecall_generic_probe;
pub mod reflection;
pub mod resolver;

pub use resolver::Guest;
