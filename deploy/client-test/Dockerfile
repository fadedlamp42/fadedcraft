# the client half of verification (server/src/client_check.rs): a minecraft
# client with no screen. headlessmc launches it offline under xvfb, in
# headless mode, so it loads every mod and applies every patch but draws
# nothing. java 17 and 21 cover minecraft 1.17 to today; headlessmc itself
# runs on the base image's java.
#
# the javas are full runtimes, not the -headless packages: players' launchers
# ship full ones, and mods that touch java.awt at startup (Particular, Seamless
# Loading Screen) fail on a headless runtime with "Can't load library:
# libawt_xawt.so". with the headless ones, Aged r21's check failed for a reason
# no player with a normal java would hit (12-05).
#
#   docker build -t fadedcraft-client-test:latest deploy/client-test
FROM eclipse-temurin:25-jre
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      openjdk-17-jre openjdk-21-jre xvfb xauth x11-xserver-utils libgl1-mesa-dri mesa-vulkan-drivers libgl1 libglu1-mesa \
      libxcursor1 libxrandr2 libxi6 libxxf86vm1 libopenal1 ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /opt/hmc
RUN curl -fsSL -o headlessmc.jar https://github.com/headlesshq/headlessmc/releases/download/3.0.0-RC9/headlessmc.jar
