# Ubuntu 24.04, multi-architecture ROS Jazzy base. Both stages use the same ROS packages.
FROM ros:jazzy-ros-base-noble@sha256:72ddfbf080e5aa3f12270626523dbfd8f38a2becb494ef19d40850196bf33adb AS ros-base
SHELL ["/bin/bash", "-eo", "pipefail", "-c"]
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    python3-colcon-common-extensions python3-pykdl python3-pytest ros-jazzy-diagnostic-msgs \
    ros-jazzy-moveit-resources-panda-description ros-jazzy-robot-state-publisher \
    ros-jazzy-rviz2 ros-jazzy-rosbag2 ros-jazzy-rosbag2-storage-default-plugins \
    && rm -rf /var/lib/apt/lists/*

FROM ros-base AS dev
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl git libfontconfig-dev libsdl2-dev pkg-config python3-venv \
    && rm -rf /var/lib/apt/lists/*
COPY docker/requirements.txt /opt/mmic/requirements.txt
RUN python3 -m venv --system-site-packages /opt/mmic/venv && \
    /opt/mmic/venv/bin/pip install --no-cache-dir --only-binary=:all: --require-hashes -r /opt/mmic/requirements.txt

# Ubuntu Noble can ship with an existing uid 1000 account.
ARG DEV_UID=1000
ARG DEV_GID=1000
RUN if id ubuntu >/dev/null 2>&1; then userdel ubuntu; fi && \
    if ! getent group "$DEV_GID" >/dev/null; then groupadd -g "$DEV_GID" developer; fi && \
    useradd -m -u "$DEV_UID" -g "$DEV_GID" -s /bin/bash developer
USER developer
ENV HOME=/home/developer \
    PATH=/home/developer/.cargo/bin:/opt/mmic/venv/bin:${PATH} \
    CARGO_TARGET_DIR=/home/developer/build/target \
    MMIC_DEV_CONTAINER=1 PYTHONDONTWRITEBYTECODE=1
WORKDIR /home/developer
COPY franka-control/rust-toolchain.toml /opt/mmic/rust-toolchain.toml
RUN case "$(uname -m)" in \
        x86_64) hash=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55 ;; \
        aarch64) hash=9f608c142e0e38a78957d0661ba1dfaf0b6fb37184cfaa4b9a0aa57af6184282 ;; \
        *) exit 1 ;; esac && \
    curl -fsSL --retry 3 "https://static.rust-lang.org/rustup/archive/1.29.3/$(uname -m)-unknown-linux-gnu/rustup-init" -o rustup-init && \
    echo "$hash  rustup-init" | sha256sum -c - && chmod +x rustup-init && \
    channel=$(python3 -c 'import tomllib; print(tomllib.load(open("/opt/mmic/rust-toolchain.toml","rb"))["toolchain"]["channel"])') && \
    ./rustup-init -y --no-modify-path --profile minimal --default-toolchain "$channel" \
        --component rustfmt,clippy,rust-src,rust-analyzer && rm rustup-init
# Populate the offline cache before mounting the checkout. No host build artifacts enter the image.
COPY franka-control/Cargo.toml franka-control/Cargo.lock /opt/mmic/
RUN mkdir -p build/target preload/src && cd preload && cp /opt/mmic/Cargo.* . && \
    touch src/main.rs && cargo fetch --locked && cd .. && rm -r preload && \
    echo 'source /opt/ros/jazzy/setup.bash' >> .bashrc && \
    echo 'if [[ -f ~/build/ros/install/local_setup.bash ]]; then source ~/build/ros/install/local_setup.bash; fi' >> .bashrc
ENV CARGO_NET_OFFLINE=true
WORKDIR /workspace
CMD ["bash"]

FROM ros-base AS monitor
WORKDIR /ws
COPY ros2_ws/src/mmic_bridge /ws/src/mmic_bridge
RUN source /opt/ros/jazzy/setup.bash && colcon build --packages-select mmic_bridge && \
    source install/setup.bash && python3 -m unittest discover -s src/mmic_bridge/test -v && \
    ros2 launch mmic_bridge monitor.launch.py --show-args
COPY --chmod=755 docker/entrypoint.sh /mmic-entry
ENTRYPOINT ["/mmic-entry"]
CMD ["ros2","launch","mmic_bridge","monitor.launch.py"]
