from pybricks.hubs import PrimeHub
from pybricks.pupdevices import Motor, ColorSensor, UltrasonicSensor, ForceSensor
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
robot.straight (1500) 




