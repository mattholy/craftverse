(module
 (import "cv2" "coord" (func $coord (param i32) (result i64)))
 (import "cv2" "brightness" (func $brightness (param i32)))
 (global (export "cv_abi") i32 (i32.const 2))
 (func (export "on_signal") (param i64) (param $level i32)
   ;; Lighthouse responds to a powered port above sea floor.
   (call $brightness (select (i32.const 15) (i32.const 0)
     (i32.and (i32.gt_s (local.get $level) (i32.const 0))
              (i64.gt_s (call $coord (i32.const 1)) (i64.const 0)))))))
