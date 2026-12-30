(module
  (import "cv1" "schedule" (func $schedule (param i32 i32)))
  (global (export "cv_abi") i32 (i32.const 1))
  (memory 1)
  (func (export "on_signal") (param i64) (param $mode i32)
    (local $count i32)
    (if (i32.eqz (local.get $mode)) (then return))
    (call $schedule (i32.const 1) (i32.const 0))
    (if (i32.eq (local.get $mode) (i32.const 1))
      (then (loop $spin (br $spin))))
    (if (i32.eq (local.get $mode) (i32.const 2))
      (then (drop (memory.grow (i32.const 16)))))
    (if (i32.eq (local.get $mode) (i32.const 3))
      (then (loop $flood
        (call $schedule (i32.const 1) (i32.const 0))
        (br $flood))))
    (if (i32.eq (local.get $mode) (i32.const 4))
      (then
        (drop (memory.grow (i32.const 15)))
        (local.set $count (i32.const 31))
        (loop $fill
          (call $schedule (i32.const 1) (i32.const 0))
          (br_if $fill (local.tee $count (i32.sub (local.get $count) (i32.const 1)))))))))
