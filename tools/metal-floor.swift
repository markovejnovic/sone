import Darwin
import Foundation
import Metal

func footprint() -> (now: Double, peak: Double) {
    var info = rusage_info_v4()
    _ = withUnsafeMutablePointer(to: &info) { pointer in
        pointer.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) {
            proc_pid_rusage(getpid(), RUSAGE_INFO_V4, $0)
        }
    }
    return (Double(info.ri_phys_footprint) / 1e6, Double(info.ri_lifetime_max_phys_footprint) / 1e6)
}

guard let device = MTLCreateSystemDefaultDevice(), let queue = device.makeCommandQueue() else {
    FileHandle.standardError.write("metal-floor: no Metal device\n".data(using: .utf8)!)
    exit(1)
}
let target = MTLTextureDescriptor.texture2DDescriptor(
    pixelFormat: .bgra8Unorm, width: 760, height: 1320, mipmapped: false)
target.usage = [.renderTarget]
target.storageMode = .private
guard let texture = device.makeTexture(descriptor: target), let buffer = queue.makeCommandBuffer()
else {
    FileHandle.standardError.write("metal-floor: no render target\n".data(using: .utf8)!)
    exit(1)
}
let pass = MTLRenderPassDescriptor()
pass.colorAttachments[0].texture = texture
pass.colorAttachments[0].loadAction = .clear
pass.colorAttachments[0].storeAction = .store
buffer.makeRenderCommandEncoder(descriptor: pass)?.endEncoding()
buffer.commit()
buffer.waitUntilCompleted()
Thread.sleep(forTimeInterval: 2)
let (now, peak) = footprint()
print(String(format: "floor %.1f MB, %.1f MB 2 s later", peak, now))
