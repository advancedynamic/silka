//! End-to-end tests for tracking, dirty marking, batching, and scope identity.
//! All pure logic — no GPU, no window.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;
use crate::scheduler::{Dirty, FrameScheduler};

/// Records how many times `on_wake` fired, along with the last reason.
#[derive(Clone, Default)]
struct Build {
    count: Rc<Cell<u32>>,
    last: Rc<Cell<Dirty>>,
}

impl Build {
    fn install(rt: &Runtime) -> Self {
        let b = Build::default();
        let c = b.clone();
        rt.on_wake(move |d| {
            c.count.set(c.count.get() + 1);
            c.last.set(d);
        });
        b
    }

    fn count(&self) -> u32 {
        self.count.get()
    }
}

fn count_up() -> Rc<Cell<u32>> {
    Rc::new(Cell::new(0))
}

// ---------------------------------------------------------------------------
// Hooks / component-local state
// ---------------------------------------------------------------------------

#[test]
fn use_signal_creates_state_once_and_survives_rebuilds() {
    let rt = Runtime::new();
    let init = count_up();
    let visible: Rc<RefCell<Vec<i32>>> = Rc::new(RefCell::new(Vec::new()));

    let i = init.clone();
    let t = visible.clone();
    let body = move || {
        let s = use_signal(|| {
            i.set(i.get() + 1);
            10i32
        });
        t.borrow_mut().push(s.peek());
        s
    };

    let a = rt.build_root(&body);
    a.set(42);
    let b = rt.build_root(body);

    assert_eq!(a, b, "the same hook must return the same signal");
    assert_eq!(init.get(), 1, "init runs only on the first build");
    assert_eq!(*visible.borrow(), vec![10, 42], "the state survives");
    assert_eq!(rt.hook_count(rt.root()), 1);
}

#[test]
#[should_panic(expected = "the number of use_signal calls changed")]
fn conditional_hook_is_rejected() {
    let rt = Runtime::new();
    let two = Rc::new(Cell::new(true));
    let d = two.clone();
    let body = move || {
        use_signal(|| 1i32);
        if d.get() {
            use_signal(|| 2i32);
        }
    };
    rt.build_root(&body);
    two.set(false);
    rt.build_root(body);
}

#[test]
#[should_panic(expected = "the order of use_signal calls changed")]
fn a_hook_that_changes_type_is_rejected() {
    let rt = Runtime::new();
    let first = Rc::new(Cell::new(true));
    let p = first.clone();
    let body = move || {
        if p.get() {
            use_signal(|| 1i32);
        } else {
            use_signal(String::new);
        }
    };
    rt.build_root(&body);
    first.set(false);
    rt.build_root(body);
}

#[test]
#[should_panic(expected = "use_signal may only be called while a component is being built")]
fn use_signal_outside_a_build_is_rejected() {
    let _rt = Runtime::new();
    use_signal(|| 0i32);
}

#[test]
fn current_scope_is_set_only_while_building() {
    let rt = Runtime::new();
    assert_eq!(current_scope(), None);
    rt.build_root(|| {
        assert_eq!(current_scope(), Some(rt.root()));
        scope("child", || {
            assert_ne!(current_scope(), Some(rt.root()));
        });
        assert_eq!(current_scope(), Some(rt.root()));
    });
    assert_eq!(current_scope(), None);
}

// ---------------------------------------------------------------------------
// Dependency tracking
// ---------------------------------------------------------------------------

#[test]
fn reading_during_a_build_subscribes() {
    let rt = Runtime::new();
    let s = rt.signal(0i32);
    assert_eq!(rt.subscriber_count(s.id()), 0);

    rt.build_root(|| {
        let _ = s.get();
    });
    assert_eq!(rt.subscriber_count(s.id()), 1);
    assert_eq!(rt.dependency_count(rt.root()), 1);
}

#[test]
fn reading_outside_a_build_does_not_subscribe() {
    let rt = Runtime::new();
    let s = rt.signal(0i32);
    assert_eq!(s.get(), 0);
    s.with(|v| assert_eq!(*v, 0));
    assert_eq!(
        rt.subscriber_count(s.id()),
        0,
        "an event handler must not become a reader"
    );
}

#[test]
fn peek_never_subscribes() {
    let rt = Runtime::new();
    let s = rt.signal(1i32);
    rt.build_root(|| {
        assert_eq!(s.peek(), 1);
        s.peek_with(|v| assert_eq!(*v, 1));
    });
    assert_eq!(rt.subscriber_count(s.id()), 0);
}

#[test]
fn untracked_cancels_tracking() {
    let rt = Runtime::new();
    let tracked = rt.signal(1i32);
    let idle = rt.signal(2i32);
    rt.build_root(|| {
        let _ = tracked.get();
        untracked(|| {
            let _ = idle.get();
        });
    });
    assert_eq!(rt.subscriber_count(tracked.id()), 1);
    assert_eq!(rt.subscriber_count(idle.id()), 0);
    assert_eq!(rt.dependency_count(rt.root()), 1);
}

#[test]
fn subscriptions_are_not_duplicated_by_repeated_reads() {
    let rt = Runtime::new();
    let s = rt.signal(0i32);
    rt.build_root(|| {
        let _ = s.get();
        let _ = s.get();
        s.with(|_| {});
    });
    assert_eq!(rt.subscriber_count(s.id()), 1);
    assert_eq!(rt.dependency_count(rt.root()), 1);
}

#[test]
fn stale_subscriptions_are_released_on_rebuild() {
    let rt = Runtime::new();
    let a = rt.signal(1i32);
    let b = rt.signal(2i32);
    let read_a = Rc::new(Cell::new(true));
    let f = read_a.clone();
    let body = move || {
        if f.get() {
            let _ = a.get();
        } else {
            let _ = b.get();
        }
    };

    rt.build_root(&body);
    assert_eq!(rt.subscriber_count(a.id()), 1);
    assert_eq!(rt.subscriber_count(b.id()), 0);

    read_a.set(false);
    rt.build_root(body);
    assert_eq!(
        rt.subscriber_count(a.id()),
        0,
        "a component that stops reading must stop being woken"
    );
    assert_eq!(rt.subscriber_count(b.id()), 1);

    a.set(99);
    assert!(!rt.is_dirty(rt.root()));
    b.set(99);
    assert!(rt.is_dirty(rt.root()));
}

#[test]
fn two_runtimes_on_one_thread_do_not_contaminate_each_other() {
    let a = Runtime::new();
    let b = Runtime::new();
    let sa = a.signal(1i32);
    let sb = b.signal(2i32);

    b.build_root(|| {
        let _ = sa.get();
        let _ = sb.get();
    });

    assert_eq!(
        a.subscriber_count(sa.id()),
        0,
        "a cross-runtime subscription is not recorded"
    );
    assert_eq!(b.subscriber_count(sb.id()), 1);
    assert_eq!(sa.peek(), 1);
    assert_eq!(sb.peek(), 2);
}

// ---------------------------------------------------------------------------
// Dirty marking
// ---------------------------------------------------------------------------

#[test]
fn a_signal_without_readers_does_not_wake_the_renderer() {
    let rt = Runtime::new();
    let build = Build::install(&rt);
    let s = rt.signal(0i32);
    s.set(1);
    s.set(2);
    assert_eq!(build.count(), 0, "render only when really dirty");
    assert_eq!(rt.dirty_len(), 0);
    assert_eq!(s.peek(), 2);
}

#[test]
fn writing_marks_readers_dirty_and_wakes_once() {
    let rt = Runtime::new();
    let build = Build::install(&rt);
    let s = rt.signal(0i32);
    rt.build_root(|| {
        let _ = s.get();
    });

    s.set(1);
    assert!(rt.is_dirty(rt.root()));
    assert_eq!(build.count(), 1);
    assert_eq!(build.last.get(), SIGNAL_DIRTY);
    assert_eq!(rt.dirty_len(), 1, "there are no duplicate dirty entries");
}

#[test]
fn update_marks_dirty() {
    let rt = Runtime::new();
    let s = rt.signal(vec![1i32, 2]);
    rt.build_root(|| {
        s.with(|v| assert_eq!(v.len(), 2));
    });
    s.update(|v| v.push(3));
    assert!(rt.is_dirty(rt.root()));
    assert_eq!(s.peek().len(), 3);
}

#[test]
fn replace_returns_the_old_value() {
    let rt = Runtime::new();
    let s = rt.signal(String::from("old"));
    assert_eq!(s.replace("new".into()), "old");
    assert_eq!(s.peek(), "new");
}

#[test]
fn set_if_changed_is_silent_when_the_value_is_equal() {
    let rt = Runtime::new();
    let build = Build::install(&rt);
    let s = rt.signal(7i32);
    rt.build_root(|| {
        let _ = s.get();
    });

    assert!(!s.set_if_changed(7));
    assert!(!rt.is_dirty(rt.root()));
    assert_eq!(build.count(), 0);

    assert!(s.set_if_changed(8));
    assert!(rt.is_dirty(rt.root()));
    assert_eq!(build.count(), 1);
}

// ---------------------------------------------------------------------------
// Batching
// ---------------------------------------------------------------------------

#[test]
fn batch_wakes_the_renderer_once_for_many_writes() {
    let p = tree();
    let build = Build::install(&p.rt);

    p.rt.batch(|| {
        p.s_left.set(1);
        p.s_right.set(2);
        p.s_bottom.set(3);
        assert_eq!(
            p.s_left.peek(),
            1,
            "the value changes immediately, not at the end"
        );
        assert!(p.rt.is_dirty(p.left), "dirty is also marked immediately");
        assert_eq!(build.count(), 0, "only the notification is deferred");
    });

    assert_eq!(build.count(), 1, "three dirty components, one wake");
    assert_eq!(p.rt.drain_dirty(), vec![p.left, p.right]);
}

#[test]
fn without_batch_every_new_component_wakes() {
    let p = tree();
    let build = Build::install(&p.rt);
    p.s_left.set(1);
    p.s_right.set(2);
    p.s_bottom.set(3);
    assert_eq!(build.count(), 3);
}

#[test]
fn marking_an_already_dirty_scope_does_not_poke_the_platform_again() {
    let p = tree();
    let build = Build::install(&p.rt);
    p.s_right.set(1);
    p.s_right.set(2);
    assert_eq!(
        build.count(),
        1,
        "a frame is already scheduled — no need to poke twice"
    );
    assert_eq!(p.rt.dirty_len(), 1);

    p.rt.drain_dirty();
    p.s_right.set(3);
    assert_eq!(
        build.count(),
        2,
        "once the queue is served, a new write schedules again"
    );
}

#[test]
fn nested_batches_flush_only_at_the_outermost() {
    let rt = Runtime::new();
    let build = Build::install(&rt);
    let s = rt.signal(0i32);
    rt.build_root(|| {
        let _ = s.get();
    });

    rt.batch(|| {
        assert!(rt.is_batching());
        s.set(1);
        rt.batch(|| {
            s.set(2);
        });
        assert_eq!(build.count(), 0, "the inner batch must not flush");
    });
    assert!(!rt.is_batching());
    assert_eq!(build.count(), 1);
}

#[test]
fn a_batch_without_changes_does_not_wake() {
    let rt = Runtime::new();
    let build = Build::install(&rt);
    rt.batch(|| {});
    assert_eq!(build.count(), 0);
}

#[test]
fn batch_returns_its_value_and_still_flushes_on_panic() {
    let rt = Runtime::new();
    let build = Build::install(&rt);
    let s = rt.signal(0i32);
    rt.build_root(|| {
        let _ = s.get();
    });

    assert_eq!(rt.batch(|| 5), 5);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        rt.batch(|| {
            s.set(1);
            panic!("boom");
        })
    }));
    assert!(result.is_err());
    assert!(!rt.is_batching(), "the batch depth must be restored");
    assert_eq!(
        build.count(),
        1,
        "dirty marks already recorded are still paid"
    );
}

// ---------------------------------------------------------------------------
// Dirty queue & per-component rebuild
// ---------------------------------------------------------------------------

/// Test tree: root → (`left` → `left.bottom`), `right`.
struct Tree {
    rt: Runtime,
    left: ScopeId,
    bottom: ScopeId,
    right: ScopeId,
    s_root: Signal<i32>,
    s_left: Signal<i32>,
    s_bottom: Signal<i32>,
    s_right: Signal<i32>,
}

fn tree() -> Tree {
    let rt = Runtime::new();
    let s_root = rt.signal(0i32);
    let s_left = rt.signal(0i32);
    let s_bottom = rt.signal(0i32);
    let s_right = rt.signal(0i32);
    rt.build_root(|| {
        let _ = s_root.get();
        scope("left", || {
            let _ = s_left.get();
            scope("bottom", || {
                let _ = s_bottom.get();
            });
        });
        scope("right", || {
            let _ = s_right.get();
        });
    });
    let child = rt.children(rt.root());
    let left = child[0];
    let right = child[1];
    let bottom = rt.children(left)[0];
    Tree {
        rt,
        left,
        bottom,
        right,
        s_root,
        s_left,
        s_bottom,
        s_right,
    }
}

#[test]
fn depth_and_parent_follow_the_tree_shape() {
    let p = tree();
    assert_eq!(p.rt.depth(p.rt.root()), Some(0));
    assert_eq!(p.rt.depth(p.left), Some(1));
    assert_eq!(p.rt.depth(p.bottom), Some(2));
    assert_eq!(p.rt.parent(p.bottom), Some(p.left));
    assert_eq!(p.rt.parent(p.rt.root()), None);
    assert_eq!(p.rt.key(p.right), Some(Key::text("right")));
    assert_eq!(p.rt.key(p.rt.root()), Some(Key::Root));
    assert_eq!(p.rt.live_scopes(), 4);
}

#[test]
fn drain_dirty_sorts_from_root_to_leaf() {
    let p = tree();
    p.rt.batch(|| {
        p.s_bottom.set(1);
        p.s_right.set(1);
    });
    assert_eq!(p.rt.drain_dirty(), vec![p.right, p.bottom]);
}

#[test]
fn drain_dirty_prunes_descendants_of_a_scope_that_is_also_dirty() {
    let p = tree();
    p.rt.batch(|| {
        p.s_bottom.set(1);
        p.s_left.set(1);
        p.s_right.set(1);
    });
    let queued = p.rt.drain_dirty();
    assert_eq!(
        queued,
        vec![p.left, p.right],
        "rebuilding `left` has already rebuilt `bottom`"
    );
    assert!(!p.rt.is_dirty(p.bottom), "the pruned mark is cleared too");
}

#[test]
fn a_dirty_root_swallows_the_whole_tree() {
    let p = tree();
    p.rt.batch(|| {
        p.s_root.set(1);
        p.s_left.set(1);
        p.s_bottom.set(1);
        p.s_right.set(1);
    });
    assert_eq!(p.rt.drain_dirty(), vec![p.rt.root()]);
}

#[test]
fn drain_dirty_clears_the_queue() {
    let p = tree();
    p.s_right.set(1);
    assert_eq!(p.rt.drain_dirty(), vec![p.right]);
    assert!(p.rt.drain_dirty().is_empty());
    assert!(!p.rt.is_dirty(p.right));

    // Once drained, the next write is still recorded.
    p.s_right.set(2);
    assert_eq!(p.rt.drain_dirty(), vec![p.right]);
}

#[test]
fn drain_dirty_skips_dead_scopes() {
    let p = tree();
    p.s_right.set(1);
    // `right` disappears from the tree before it can be serviced.
    let s_root = p.s_root;
    let s_left = p.s_left;
    let s_bottom = p.s_bottom;
    p.rt.build_root(|| {
        let _ = s_root.get();
        scope("left", || {
            let _ = s_left.get();
            scope("bottom", || {
                let _ = s_bottom.get();
            });
        });
    });
    assert!(!p.rt.is_scope_alive(p.right));
    assert!(p.rt.drain_dirty().is_empty());
}

#[test]
fn a_per_component_rebuild_does_not_touch_its_siblings() {
    let rt = Runtime::new();
    let left_signal = rt.signal(0i32);
    let n_left = count_up();
    let n_right = count_up();

    let nk = n_left.clone();
    let nn = n_right.clone();
    let build_left = move || {
        nk.set(nk.get() + 1);
        let _ = left_signal.get();
    };
    let build_right = move || {
        nn.set(nn.get() + 1);
    };

    rt.build_root(|| {
        scope("left", &build_left);
        scope("right", build_right);
    });
    assert_eq!((n_left.get(), n_right.get()), (1, 1));

    left_signal.set(1);
    let queued = rt.drain_dirty();
    assert_eq!(queued.len(), 1);
    for id in queued {
        rt.rebuild(id, &build_left).expect("the scope is alive");
    }
    assert_eq!(
        (n_left.get(), n_right.get()),
        (2, 1),
        "only the reading component is rebuilt"
    );
}

#[test]
fn rebuilding_a_dead_scope_returns_none() {
    let p = tree();
    let s_root = p.s_root;
    p.rt.build_root(|| {
        let _ = s_root.get();
    });
    assert!(!p.rt.is_scope_alive(p.left));
    assert_eq!(p.rt.rebuild(p.left, || 1), None);
}

// ---------------------------------------------------------------------------
// Scope identity & dynamic lists
// ---------------------------------------------------------------------------

fn build_list(rt: &Runtime, item: &[i64]) -> Vec<Signal<i64>> {
    rt.build_root(|| {
        list(
            item.iter().copied(),
            |id| Key::num(*id),
            |id| use_signal(|| *id * 10),
        )
    })
}

#[test]
fn children_are_recognised_by_key_not_position() {
    let rt = Runtime::new();
    let a = build_list(&rt, &[1, 2, 3]);
    let initial = rt.children(rt.root());
    a[1].set(999);

    // Insert a new item at the front: existing identities must not shift.
    let b = build_list(&rt, &[0, 1, 2, 3]);
    let after = rt.children(rt.root());
    assert_eq!(&after[1..], &initial[..], "the old scope is reused");
    assert_eq!(b[2].peek(), 999, "state follows its key, not its position");
    assert_eq!(b[0].peek(), 0, "a new item gets fresh state");
    assert_eq!(rt.live_scopes(), 5);
}

#[test]
fn swapping_the_order_moves_scopes_not_state() {
    let rt = Runtime::new();
    let initial_signal = build_list(&rt, &[1, 2, 3]);
    initial_signal[0].set(111);
    let initial = rt.children(rt.root());

    let back = build_list(&rt, &[3, 2, 1]);
    assert_eq!(
        rt.children(rt.root()),
        vec![initial[2], initial[1], initial[0]]
    );
    assert_eq!(back[2].peek(), 111);
    assert_eq!(initial_signal[0], back[2], "it really is the same signal");
    assert_eq!(rt.live_scopes(), 4);
}

#[test]
fn a_missing_child_is_dropped_with_its_state_and_subscriptions() {
    let rt = Runtime::new();
    let shared = rt.signal(0i32);
    let save: Rc<RefCell<Vec<Signal<i64>>>> = Rc::new(RefCell::new(Vec::new()));

    let s = save.clone();
    let build = |item: &[i64]| {
        let s = s.clone();
        rt.build_root(|| {
            s.borrow_mut().clear();
            let v = list(
                item.iter().copied(),
                |id| Key::num(*id),
                |id| {
                    let sig = use_signal(|| *id * 10);
                    let _ = shared.get();
                    sig
                },
            );
            *s.borrow_mut() = v;
        });
    };

    build(&[1, 2, 3]);
    let child = rt.children(rt.root());
    let missing_signal = save.borrow()[1];
    assert_eq!(rt.live_scopes(), 4);
    assert_eq!(
        rt.live_signals(),
        4,
        "1 runtime signal + 3 owned by children"
    );
    assert_eq!(rt.subscriber_count(shared.id()), 3);

    build(&[1, 3]);
    assert!(!rt.is_scope_alive(child[1]));
    assert!(!rt.is_signal_alive(missing_signal.id()));
    assert_eq!(rt.live_scopes(), 3);
    assert_eq!(rt.live_signals(), 3);
    assert_eq!(
        rt.subscriber_count(shared.id()),
        2,
        "the dead child's subscriptions must be released too"
    );
}

#[test]
fn disposing_a_subtree_disposes_all_its_descendants() {
    let rt = Runtime::new();
    let shown = Rc::new(Cell::new(true));
    let t = shown.clone();
    let body = move || {
        if t.get() {
            scope("branch", || {
                use_signal(|| 1i32);
                scope("branch", || {
                    use_signal(|| 2i32);
                });
            });
        }
    };

    rt.build_root(&body);
    assert_eq!(rt.live_scopes(), 3);
    assert_eq!(rt.live_signals(), 2);

    shown.set(false);
    rt.build_root(body);
    assert_eq!(rt.live_scopes(), 1, "only the root remains");
    assert_eq!(
        rt.live_signals(),
        0,
        "the descendants' state is dropped too"
    );
}

#[test]
fn arena_slots_are_reused_without_reviving_old_ids() {
    let rt = Runtime::new();
    let key = Rc::new(Cell::new("a"));
    let k = key.clone();
    let body = move || {
        scope(k.get(), || {});
    };

    rt.build_root(&body);
    let old = rt.children(rt.root())[0];

    // The old child is only freed at the end of the build, so "b" gets a fresh
    // slot ...
    key.set("b");
    rt.build_root(&body);
    assert!(!rt.is_scope_alive(old));

    // ... and the now-free slot of "a" is reused by "c".
    key.set("c");
    rt.build_root(body);
    let new = rt.children(rt.root())[0];

    assert_eq!(old.index(), new.index(), "the arena slot is reused");
    assert_ne!(
        old.generation(),
        new.generation(),
        "the generation rises so an old ID never matches again"
    );
    assert!(!rt.is_scope_alive(old));
    assert!(rt.is_scope_alive(new));
    assert_eq!(rt.live_scopes(), 2);
}

#[test]
#[should_panic(expected = "duplicate key")]
fn duplicate_keys_among_siblings_are_rejected() {
    let rt = Runtime::new();
    rt.build_root(|| {
        scope("a", || {});
        scope("a", || {});
    });
}

#[test]
fn the_same_key_under_different_parents_does_not_clash() {
    let rt = Runtime::new();
    rt.build_root(|| {
        scope("left", || {
            scope("content", || {});
        });
        scope("right", || {
            scope("content", || {});
        });
    });
    assert_eq!(rt.live_scopes(), 5);
}

#[test]
fn text_and_number_keys_are_never_confused() {
    assert_ne!(Key::from(7), Key::from("7"));
    assert_eq!(Key::from(7u32), Key::Num(7));
    assert_eq!(Key::from(String::from("x")), Key::text("x"));
    assert_eq!(Key::Num(3).to_string(), "3");
    assert_eq!(format!("{:?}", Key::text("row")), "Key(\"row\")");
}

// ---------------------------------------------------------------------------
// Signal lifetimes & errors that must read clearly
// ---------------------------------------------------------------------------

#[test]
fn signal_ownership_can_be_read_from_the_runtime() {
    let rt = Runtime::new();
    let global = rt.signal(0i32);
    let local: Rc<Cell<Option<Signal<i32>>>> = Rc::new(Cell::new(None));
    let l = local.clone();
    rt.build_root(move || {
        scope("a", || {
            l.set(Some(use_signal(|| 1i32)));
        });
    });
    let child = rt.children(rt.root())[0];
    assert_eq!(rt.signal_owner(global.id()), None, "runtime-owned signal");
    assert_eq!(rt.signal_owner(local.get().unwrap().id()), Some(child));
}

#[test]
fn a_runtime_owned_signal_lives_as_long_as_the_runtime() {
    let rt = Runtime::new();
    let global = rt.signal(1i32);
    rt.build_root(|| {
        scope("a", || {
            let _ = global.get();
        });
    });
    rt.build_root(|| {});
    assert!(global.is_alive());
    assert_eq!(rt.subscriber_count(global.id()), 0);
    global.set(2);
    assert_eq!(global.peek(), 2);
}

#[test]
#[should_panic(expected = "is already dead")]
fn a_signal_whose_owner_scope_was_disposed_is_reported_clearly() {
    let rt = Runtime::new();
    let save: Rc<Cell<Option<Signal<i32>>>> = Rc::new(Cell::new(None));
    let s = save.clone();
    rt.build_root(|| {
        scope("a", || {
            s.set(Some(use_signal(|| 5i32)));
        });
    });
    rt.build_root(|| {});
    let off = save.get().unwrap();
    assert!(!off.is_alive());
    let _ = off.get();
}

#[test]
#[should_panic(expected = "recursive access")]
fn recursive_access_to_the_same_signal_is_reported_clearly() {
    let rt = Runtime::new();
    let s = rt.signal(1i32);
    s.with(|_| {
        let _ = s.peek();
    });
}

#[test]
fn reading_another_signal_inside_with_is_still_allowed() {
    let rt = Runtime::new();
    let a = rt.signal(1i32);
    let b = rt.signal(2i32);
    let count = a.with(|x| *x + b.peek());
    assert_eq!(count, 3);
}

#[test]
fn a_copied_signal_goes_into_an_event_handler_closure() {
    let rt = Runtime::new();
    let count = rt.signal(0i32);
    rt.build_root(|| {
        // Read during the build (so it subscribes) ...
        let _text = format!("Value: {}", count.get());
    });
    // ... then used again from a 'static closure, without cloning.
    let on_press: Box<dyn Fn()> = Box::new(move || count.set(count.peek() + 1));
    on_press();
    on_press();
    assert_eq!(count.peek(), 2);
    assert!(rt.is_dirty(rt.root()));
}

// ---------------------------------------------------------------------------
// Wiring to the scheduler
// ---------------------------------------------------------------------------

#[test]
fn signals_wake_the_frame_scheduler_and_stay_quiet_without_readers() {
    let rt = Runtime::new();
    let sched = Rc::new(RefCell::new(FrameScheduler::new()));
    let s = sched.clone();
    rt.on_wake(move |reason| {
        s.borrow_mut().request(reason);
    });

    let quiet = rt.signal(0i32);
    let read_out = rt.signal(0i32);
    rt.build_root(|| {
        let _ = read_out.get();
    });

    quiet.set(1);
    assert!(
        sched.borrow().is_idle(),
        "a signal without readers must not wake the GPU"
    );

    read_out.set(1);
    assert!(!sched.borrow().is_idle());
    assert!(sched
        .borrow()
        .pending()
        .contains(Dirty::LAYOUT | Dirty::PAINT));

    // The frame begins: the scheduler's dirty flags clear, the rebuild queue is
    // serviced.
    let start = sched.borrow_mut().begin_frame(std::time::Instant::now());
    assert!(sched.borrow().is_idle());
    assert_eq!(rt.drain_dirty(), vec![rt.root()]);
    sched
        .borrow_mut()
        .end_frame(start, std::time::Instant::now(), true);
}

#[test]
fn debugging_the_runtime_names_the_arena_contents() {
    let rt = Runtime::new();
    rt.signal(0i32);
    let text = format!("{rt:?}");
    assert!(text.contains("scopes: 1"), "{text}");
    assert!(text.contains("signals: 1"), "{text}");
}
