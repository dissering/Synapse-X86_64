//! Keep uncommon loop payloads out of every Statement slot. The forwarding
//! implementations preserve each payload's selectors and early-stop behavior.
use crate::{GenericForNext, LValue, LocalRw, NumForInit, NumForNext, NumericFor, RValue, RcLocal, SideEffects, Statement, Traverse};
use crate::traverse::PreOrPost;
use itertools::Either;

macro_rules! boxed_statement {
    ($($node:ident),+ $(,)?) => { $(
        impl From<$node> for Statement {
            fn from(node: $node) -> Self { Self::$node(Box::new(node)) }
        }
        impl TryFrom<Statement> for $node {
            type Error = &'static str;
            fn try_from(statement: Statement) -> Result<Self, Self::Error> {
                <Statement as TryInto<Box<$node>>>::try_into(statement).map(|node| *node)
            }
        }
        impl SideEffects for Box<$node> {
            fn has_side_effects(&self) -> bool { self.as_ref().has_side_effects() }
        }
        impl LocalRw for Box<$node> {
            fn visit_local_reads<'a>(&'a self, visit: &mut dyn FnMut(&'a RcLocal) -> bool) -> bool { self.as_ref().visit_local_reads(visit) }
            fn visit_local_reads_mut<'a>(&'a mut self, visit: &mut dyn FnMut(&'a mut RcLocal) -> bool) -> bool { self.as_mut().visit_local_reads_mut(visit) }
            fn any_local_read(&self, predicate: &mut dyn FnMut(&RcLocal) -> bool) -> bool { self.as_ref().any_local_read(predicate) }
            fn visit_local_writes<'a>(&'a self, visit: &mut dyn FnMut(&'a RcLocal) -> bool) -> bool { self.as_ref().visit_local_writes(visit) }
            fn visit_local_writes_mut<'a>(&'a mut self, visit: &mut dyn FnMut(&'a mut RcLocal) -> bool) -> bool { self.as_mut().visit_local_writes_mut(visit) }
            fn any_local_write(&self, predicate: &mut dyn FnMut(&RcLocal) -> bool) -> bool { self.as_ref().any_local_write(predicate) }
            fn values_read(&self) -> Vec<&RcLocal> { self.as_ref().values_read() }
            fn values_read_mut(&mut self) -> Vec<&mut RcLocal> { self.as_mut().values_read_mut() }
            fn values_written(&self) -> Vec<&RcLocal> { self.as_ref().values_written() }
            fn values_written_mut(&mut self) -> Vec<&mut RcLocal> { self.as_mut().values_written_mut() }
            fn values(&self) -> Vec<&RcLocal> { self.as_ref().values() }
            fn replace_values_read(&mut self, old: &RcLocal, new: &RcLocal) { self.as_mut().replace_values_read(old, new); }
            fn replace_values_written(&mut self, old: &RcLocal, new: &RcLocal) { self.as_mut().replace_values_written(old, new); }
            fn replace_values(&mut self, old: &RcLocal, new: &RcLocal) { self.as_mut().replace_values(old, new); }
        }
        impl Traverse for Box<$node> {
            fn visit_lvalues<'a>(&'a self, visit: &mut dyn FnMut(&'a LValue) -> bool) -> bool { self.as_ref().visit_lvalues(visit) }
            fn visit_lvalues_mut<'a>(&'a mut self, visit: &mut dyn FnMut(&'a mut LValue) -> bool) -> bool { self.as_mut().visit_lvalues_mut(visit) }
            fn visit_rvalues<'a>(&'a self, visit: &mut dyn FnMut(&'a RValue) -> bool) -> bool { self.as_ref().visit_rvalues(visit) }
            fn visit_rvalues_mut<'a>(&'a mut self, visit: &mut dyn FnMut(&'a mut RValue) -> bool) -> bool { self.as_mut().visit_rvalues_mut(visit) }
            fn lvalues(&self) -> Vec<&LValue> { self.as_ref().lvalues() }
            fn lvalues_mut(&mut self) -> Vec<&mut LValue> { self.as_mut().lvalues_mut() }
            fn rvalues(&self) -> Vec<&RValue> { self.as_ref().rvalues() }
            fn rvalues_mut(&mut self) -> Vec<&mut RValue> { self.as_mut().rvalues_mut() }
            fn traverse_rvalues_ref<F>(&self, callback: &mut F) where F: FnMut(&RValue) { self.as_ref().traverse_rvalues_ref(callback); }
            fn traverse_rvalues<F>(&mut self, callback: &mut F) where F: FnMut(&mut RValue) { self.as_mut().traverse_rvalues(callback); }
            fn post_traverse_rvalues<F, R>(&mut self, callback: &mut F) -> Option<R> where F: FnMut(&mut RValue) -> Option<R> { self.as_mut().post_traverse_rvalues(callback) }
            fn post_traverse_values<F, R>(&mut self, callback: &mut F) -> Option<R> where F: FnMut(Either<&mut LValue, &mut RValue>) -> Option<R> { self.as_mut().post_traverse_values(callback) }
            fn traverse_values<F, R>(&mut self, callback: &mut F) -> Option<R> where F: FnMut(PreOrPost, Either<&mut LValue, &mut RValue>) -> Option<R> { self.as_mut().traverse_values(callback) }
        }
    )+ };
}

boxed_statement!(NumForInit, NumForNext, NumericFor, GenericForNext);

