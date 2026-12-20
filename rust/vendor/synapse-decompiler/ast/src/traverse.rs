use crate::{LValue, RValue};
use enum_dispatch::enum_dispatch;
use itertools::Either;

pub enum PreOrPost {
    Pre,
    Post,
}

#[enum_dispatch]
pub trait Traverse {
    /// Direct children only, in the same order as `lvalues` / `rvalues`.
    /// Return false from the callback to stop without allocating a child list.
    fn visit_lvalues<'a>(&'a self, visit: &mut dyn FnMut(&'a LValue) -> bool) -> bool {
        self.lvalues().into_iter().all(visit)
    }

    fn visit_lvalues_mut<'a>(&'a mut self, visit: &mut dyn FnMut(&'a mut LValue) -> bool) -> bool {
        self.lvalues_mut().into_iter().all(visit)
    }

    fn visit_rvalues<'a>(&'a self, visit: &mut dyn FnMut(&'a RValue) -> bool) -> bool {
        self.rvalues().into_iter().all(visit)
    }

    fn visit_rvalues_mut<'a>(&'a mut self, visit: &mut dyn FnMut(&'a mut RValue) -> bool) -> bool {
        self.rvalues_mut().into_iter().all(visit)
    }

    fn lvalues(&self) -> Vec<&LValue> {
        Vec::new()
    }

    /// Borrow expressions for analysis; do not clone the AST to use a mutable
    /// walker. As with the mutable walker, closure/block bodies are separate.
    fn traverse_rvalues_ref<F>(&self, callback: &mut F)
    where
        F: FnMut(&RValue),
    {
        self.visit_lvalues(&mut |lvalue| { lvalue.traverse_rvalues_ref(callback); true });
        self.visit_rvalues(&mut |rvalue| {
            callback(rvalue);
            rvalue.traverse_rvalues_ref(callback);
            true
        });
    }

    fn lvalues_mut(&mut self) -> Vec<&mut LValue> {
        Vec::new()
    }

    fn rvalues_mut(&mut self) -> Vec<&mut RValue> {
        Vec::new()
    }

    fn rvalues(&self) -> Vec<&RValue> {
        Vec::new()
    }

    // fn traverse_lvalues(
    //     &mut self,
    //     lvalue_callback: &impl Fn(&mut LValue),
    //     rvalue_callback: &impl Fn(&mut RValue),
    // ) {
    //     self.rvalues_mut().into_iter().for_each(rvalue_callback);
    //     self.lvalues_mut().into_iter().for_each(lvalue_callback);
    //     self.lvalues_mut().into_iter().for_each(|lvalue| {
    //         lvalue.traverse_lvalues(lvalue_callback, rvalue_callback);
    //     });
    // }

    fn traverse_rvalues<F>(&mut self, callback: &mut F)
    where F: FnMut(&mut RValue),
    {
        self.visit_lvalues_mut(&mut |lvalue| { lvalue.traverse_rvalues(callback); true });
        self.visit_rvalues_mut(&mut |rvalue| {
            callback(rvalue);
            rvalue.traverse_rvalues(callback);
            true
        });
    }

    fn post_traverse_rvalues<F, R>(&mut self, callback: &mut F) -> Option<R>
    where F: FnMut(&mut RValue) -> Option<R>,
    {
        let mut result = None;
        self.visit_lvalues_mut(&mut |lvalue| {
            result = lvalue.post_traverse_rvalues(callback);
            result.is_none()
        });
        if result.is_none() {
            self.visit_rvalues_mut(&mut |rvalue| {
                result = rvalue.post_traverse_rvalues(callback).or_else(|| callback(rvalue));
                result.is_none()
            });
        }
        result
    }

    fn post_traverse_values<F, R>(&mut self, callback: &mut F) -> Option<R>
    where F: FnMut(Either<&mut LValue, &mut RValue>) -> Option<R>,
    {
        let mut result = None;
        self.visit_lvalues_mut(&mut |lvalue| {
            result = lvalue.post_traverse_values(callback).or_else(|| callback(Either::Left(lvalue)));
            result.is_none()
        });
        if result.is_none() {
            self.visit_rvalues_mut(&mut |rvalue| {
                result = rvalue.post_traverse_values(callback).or_else(|| callback(Either::Right(rvalue)));
                result.is_none()
            });
        }
        result
    }

    fn traverse_values<F, R>(&mut self, callback: &mut F) -> Option<R>
    where F: FnMut(PreOrPost, Either<&mut LValue, &mut RValue>) -> Option<R>,
    {
        let mut result = None;
        self.visit_lvalues_mut(&mut |lvalue| {
            result = callback(PreOrPost::Pre, Either::Left(lvalue))
                .or_else(|| lvalue.traverse_values(callback))
                .or_else(|| callback(PreOrPost::Post, Either::Left(lvalue)));
            result.is_none()
        });
        if result.is_none() {
            self.visit_rvalues_mut(&mut |rvalue| {
                result = callback(PreOrPost::Pre, Either::Right(rvalue))
                    .or_else(|| rvalue.traverse_values(callback))
                    .or_else(|| callback(PreOrPost::Post, Either::Right(rvalue)));
                result.is_none()
            });
        }
        result
    }
}

