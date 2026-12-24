import Darwin
import Foundation

enum Memory {
    /// 界面拆掉之后，把空出来的内存马上还给系统
    static func trim() {
        BrandIcon.forget()
        URLCache.shared.removeAllCachedResponses()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { malloc_zone_pressure_relief(nil, 0) }
    }

    /// 系统“活动监视器”里显示的那个内存数，单位 MB
    static var footprint: Double {
        var info = task_vm_info_data_t(), count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let ok = withUnsafeMutablePointer(to: &info) { $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) } }
        return ok == KERN_SUCCESS ? Double(info.phys_footprint) / 1_048_576 : 0
    }
}
