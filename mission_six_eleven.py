from pybricks.hubs import PrimeHub
from pybricks.pupdevices import Motor, ColorSensor, ColorLightMatrix,UltrasonicSensor
from pybricks.parameters import Button, Color, Direction, Port, Side, Stop
from pybricks.robotics import DriveBase
from pybricks.tools import wait, StopWatch

hub = PrimeHub()
hub.display.number(6)
#define left and right motor variable
left_motor = Motor(Port.B,Direction.COUNTERCLOCKWISE)
right_motor = Motor(Port.F,Direction.CLOCKWISE)

#define the robot with wheel and axle track
robot= DriveBase (left_motor,right_motor,wheel_diameter=60,axle_track=133)
robot.use_gyro(True)

#run = (robot.straight)

#mission one

robot.straight(695)
robot.turn(-90)
robot.straight(340)
robot.turn(120)
robot.straight(195)
robot.straight(-100)
robot.turn(85)
robot.straight(200)
robot.turn(30)
robot.straight(900)
