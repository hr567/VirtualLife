// Headless CI uses a WebGPU adapter provided by Chromium. Normal browsers choose
// their own adapter. Set PLAYWRIGHT_NATIVE_GPU=1 to exercise the host GPU.
export const browserOptions = {
  executablePath: process.env.PLAYWRIGHT_EXECUTABLE_PATH,
  args: process.env.PLAYWRIGHT_NATIVE_GPU === '1' ? [] : [
    '--enable-unsafe-webgpu', '--use-angle=swiftshader', '--use-vulkan=swiftshader',
    // On headless Linux the compositor also needs Vulkan to present WebGPU frames.
    ...(process.platform === 'linux' ? ['--enable-features=Vulkan'] : []),
  ],
};
