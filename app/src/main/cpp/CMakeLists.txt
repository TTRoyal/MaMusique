cmake_minimum_required(VERSION 3.22.1)
project(mamusique_discord C)

find_package(discord_partner_sdk REQUIRED CONFIG)

add_library(mamusique_discord SHARED discord.c)
target_compile_options(mamusique_discord PRIVATE -Wall -Os)
target_link_libraries(mamusique_discord discord_partner_sdk::discord_partner_sdk)
