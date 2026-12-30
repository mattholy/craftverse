(module
  (import "cv1" "schedule" (func $schedule (param i32 i32)))
  (global (export "cv_abi") i32 (i32.const 1))
  ;; Echo a nonzero signal one tick later, counting down to silence.
  (func (export "on_signal") (param $tick i64) (param $value i32)
    (if (local.get $value)
      (then (call $schedule (i32.const 1) (i32.sub (local.get $value) (i32.const 1)))))))
